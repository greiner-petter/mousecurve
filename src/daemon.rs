//! The daemon: grabs physical mice, applies the curve, re-emits through one uinput mouse.

use crate::accel::Modifier;
use crate::config::{self, Config};
use anyhow::{Context, Result, bail};
use evdev::raw_stream::RawDevice;
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode, PropType, RelativeAxisCode};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const VIRT_NAME: &str = "mousecurve virtual mouse";
const BTN_FIRST: u16 = 0x110; // BTN_LEFT
const BTN_LAST: u16 = 0x117; // BTN_TASK

struct Mouse {
    dev: RawDevice,
    path: PathBuf,
    name: String,
    modifier: Modifier,
    last_ms: Option<f64>,
    carry: [f64; 2],
    dx: i32,
    dy: i32,
    pending: Vec<InputEvent>,
}

fn virtual_mouse() -> Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for k in BTN_FIRST..=BTN_LAST {
        keys.insert(KeyCode::new(k));
    }
    let mut rel = AttributeSet::<RelativeAxisCode>::new();
    for r in [
        RelativeAxisCode::REL_X,
        RelativeAxisCode::REL_Y,
        RelativeAxisCode::REL_WHEEL,
        RelativeAxisCode::REL_HWHEEL,
        RelativeAxisCode::REL_WHEEL_HI_RES,
        RelativeAxisCode::REL_HWHEEL_HI_RES,
    ] {
        rel.insert(r);
    }
    let mut props = AttributeSet::<PropType>::new();
    props.insert(PropType::POINTER);
    VirtualDevice::builder()
        .context("opening /dev/uinput (see README: udev rule)")?
        .name(VIRT_NAME)
        .input_id(InputId::new(BusType::BUS_VIRTUAL, 0x1d6b, 0x0acc, 1))
        .with_keys(&keys)?
        .with_relative_axes(&rel)?
        .with_properties(&props)?
        .build()
        .context("creating the virtual mouse")
}

fn is_mouse(dev: &RawDevice) -> bool {
    let name = dev.name().unwrap_or("");
    if name == VIRT_NAME || dev.input_id().bus_type() == BusType::BUS_VIRTUAL {
        return false;
    }
    let rel_ok = dev
        .supported_relative_axes()
        .is_some_and(|r| r.contains(RelativeAxisCode::REL_X) && r.contains(RelativeAxisCode::REL_Y));
    let btn_ok = dev.supported_keys().is_some_and(|k| k.contains(KeyCode::BTN_LEFT));
    rel_ok && btn_ok
}

fn wanted(cfg: &Config, name: &str) -> bool {
    cfg.devices.is_empty() || cfg.devices.iter().any(|d| name.contains(d.as_str()))
}

fn set_nonblocking(fd: i32) {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

fn ms(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1e3).unwrap_or(0.0)
}

/// Opens and grabs mice that aren't grabbed yet. Returns true if some were denied.
fn scan(mice: &mut Vec<Mouse>, cfg: &Config) -> bool {
    let mut denied = false;
    let Ok(dir) = std::fs::read_dir("/dev/input") else { return false };
    let mut paths: Vec<PathBuf> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("event")))
        .collect();
    paths.sort();
    for path in paths {
        if mice.iter().any(|m| m.path == path) {
            continue;
        }
        let mut dev = match RawDevice::open(&path) {
            Ok(d) => d,
            Err(e) => {
                denied |= e.kind() == std::io::ErrorKind::PermissionDenied;
                continue;
            }
        };
        if !is_mouse(&dev) {
            continue;
        }
        let name = dev.name().unwrap_or("?").to_string();
        if !wanted(cfg, &name) {
            continue;
        }
        if let Err(e) = dev.grab() {
            eprintln!("mousecurve: could not grab {} ({name}): {e}", path.display());
            continue;
        }
        set_nonblocking(dev.as_raw_fd());
        eprintln!("mousecurve: grabbed {} ({name})", path.display());
        mice.push(Mouse {
            dev,
            path,
            name,
            modifier: Modifier::new(&cfg.profile),
            last_ms: None,
            carry: [0.0; 2],
            dx: 0,
            dy: 0,
            pending: Vec::new(),
        });
    }
    denied
}

fn flush(m: &mut Mouse, out: &mut VirtualDevice, syn_time: SystemTime) -> Result<()> {
    let mut events = std::mem::take(&mut m.pending);
    if m.dx != 0 || m.dy != 0 {
        let now = ms(syn_time);
        let dt = match m.last_ms {
            Some(last) => now - last,
            None => f64::MAX,
        };
        m.last_ms = Some(now);
        let time = m.modifier.clamp_time(dt);
        let r = m.modifier.modify([m.dx as f64, m.dy as f64], time);
        let x = r[0] + m.carry[0];
        let y = r[1] + m.carry[1];
        let (ix, iy) = (x.trunc(), y.trunc());
        m.carry = if (x - ix + y - iy).is_finite() { [x - ix, y - iy] } else { [0.0; 2] };
        if ix != 0.0 {
            events.push(InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_X.0, ix as i32));
        }
        if iy != 0.0 {
            events.push(InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_Y.0, iy as i32));
        }
        m.dx = 0;
        m.dy = 0;
    }
    if !events.is_empty() {
        out.emit(&events)?;
    }
    Ok(())
}

fn handle(m: &mut Mouse, out: &mut VirtualDevice, ev: InputEvent) -> Result<()> {
    let (ty, code, value) = (ev.event_type(), ev.code(), ev.value());
    if ty == EventType::SYNCHRONIZATION {
        match code {
            0 => flush(m, out, ev.timestamp())?, // SYN_REPORT
            3 => {
                // SYN_DROPPED: forget this partial frame
                m.pending.clear();
                m.dx = 0;
                m.dy = 0;
            }
            _ => {}
        }
    } else if ty == EventType::RELATIVE && code == RelativeAxisCode::REL_X.0 {
        m.dx += value;
    } else if ty == EventType::RELATIVE && code == RelativeAxisCode::REL_Y.0 {
        m.dy += value;
    } else if (ty == EventType::KEY && (BTN_FIRST..=BTN_LAST).contains(&code)) || ty == EventType::RELATIVE {
        m.pending.push(InputEvent::new(ty.0, code, value));
    }
    Ok(())
}

fn mtime(p: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn run() -> Result<()> {
    let cfg_path = config::path();
    let mut cfg = config::load()?;
    if let Err(e) = cfg.profile.validate() {
        bail!("invalid config {}: {e}", cfg_path.display());
    }
    let mut cfg_mtime = mtime(&cfg_path);
    let mut out = virtual_mouse()?;
    let mut mice: Vec<Mouse> = Vec::new();
    let mut warned = false;
    eprintln!("mousecurve: {} mode, config {}", cfg.profile.accel.mode.label(), cfg_path.display());

    let mut last_scan = Instant::now() - Duration::from_secs(10);
    loop {
        if last_scan.elapsed() >= Duration::from_secs(2) {
            let denied = scan(&mut mice, &cfg);
            if mice.is_empty() && denied && !warned {
                eprintln!("mousecurve: no permission to read mice; install the udev rule (see README) and log in again");
                warned = true;
            }
            last_scan = Instant::now();
        }

        let mut fds: Vec<libc::pollfd> =
            mice.iter().map(|m| libc::pollfd { fd: m.dev.as_raw_fd(), events: libc::POLLIN, revents: 0 }).collect();
        let r = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 500) };
        if r < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() != std::io::ErrorKind::Interrupted {
                return Err(e.into());
            }
        }

        let mut dead = Vec::new();
        for (i, pfd) in fds.iter().enumerate() {
            if pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                dead.push(i);
                continue;
            }
            if pfd.revents & libc::POLLIN == 0 {
                continue;
            }
            let m = &mut mice[i];
            let events: Vec<InputEvent> = match m.dev.fetch_events() {
                Ok(it) => it.collect(),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => {
                    dead.push(i);
                    continue;
                }
            };
            for ev in events {
                handle(m, &mut out, ev)?;
            }
        }
        for i in dead.into_iter().rev() {
            let m = mice.remove(i);
            eprintln!("mousecurve: released {} ({})", m.path.display(), m.name);
        }

        // live reload
        let mt = mtime(&cfg_path);
        if mt != cfg_mtime {
            cfg_mtime = mt;
            match config::load().and_then(|c| c.profile.validate().map(|_| c).map_err(anyhow::Error::msg)) {
                Ok(c) => {
                    let devices_changed = c.devices != cfg.devices;
                    cfg = c;
                    for m in &mut mice {
                        m.modifier = Modifier::new(&cfg.profile);
                    }
                    if devices_changed {
                        mice.clear(); // dropping releases the grab
                        last_scan = Instant::now() - Duration::from_secs(10);
                    }
                    eprintln!("mousecurve: reloaded config ({} mode)", cfg.profile.accel.mode.label());
                }
                Err(e) => eprintln!("mousecurve: keeping the old config, new one is invalid: {e:#}"),
            }
        }
    }
}
