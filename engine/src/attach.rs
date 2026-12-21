use crate::{layout, session};
use anyhow::{Context, bail};
use libbpf_rs::skel::{OpenSkel, SkelBuilder};
use libbpf_rs::{MapCore, MapFlags};
use log::info;
use mousecurve_core::engine::{self, HID_DEVICES, PIN_ROOT, Params, Stats};
use std::fs;
use std::io;
use std::mem::MaybeUninit;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

mod skel {
    include!(concat!(env!("OUT_DIR"), "/mousecurve.skel.rs"));
}

const BPF_FS: &str = "/sys/fs/bpf";
const _: () = assert!(size_of::<skel::types::stats>() == size_of::<Stats>());

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// systemd mounts the BPF filesystem as 0700; users need to pass through it to reach the curve.
fn open_pin_root() -> io::Result<()> {
    let mode = fs::metadata(BPF_FS)?.permissions().mode();
    if mode & 0o011 != 0o011 {
        set_mode(Path::new(BPF_FS), mode | 0o011)?;
    }
    fs::create_dir_all(PIN_ROOT)?;
    set_mode(Path::new(PIN_ROOT), 0o755)
}

fn hid_id(device: &str) -> anyhow::Result<i32> {
    let suffix = device.rsplit('.').next().unwrap_or_default();
    i32::from_str_radix(suffix, 16).with_context(|| format!("{device} is not a HID device name"))
}

pub fn attach(device: &str) -> anyhow::Result<()> {
    let sysfs = Path::new(HID_DEVICES).join(device);
    // The input devices that name a mouse appear with its driver, and udev sends "bind" then.
    if !sysfs.join("driver").exists() {
        return Ok(());
    }
    let descriptor = fs::read(sysfs.join("report_descriptor")).with_context(|| format!("reading {device}"))?;
    let Some(layout) = layout::find(&descriptor).with_context(|| format!("reading {device}'s reports"))? else {
        return Ok(());
    };
    detach(device)?;

    let mut storage = MaybeUninit::uninit();
    let mut open = skel::MousecurveSkelBuilder::default().open(&mut storage).context("opening the BPF object")?;
    open.struct_ops.mousecurve_mut().hid_id = hid_id(device)?;
    open.maps.rodata_data.as_deref_mut().context("the BPF object has no .rodata")?.layout = skel::types::layout {
        report_id: u32::from(layout.report_id),
        x_bit: layout.x.bits.start as u32,
        x_size: layout.x.bits.len() as u32,
        y_bit: layout.y.bits.start as u32,
        y_size: layout.y.bits.len() as u32,
        x_minimum: i32::from(layout.x.logical_minimum),
        x_maximum: i32::from(layout.x.logical_maximum),
        y_minimum: i32::from(layout.y.logical_minimum),
        y_maximum: i32::from(layout.y.logical_maximum),
    };
    let mut skel = open.load().with_context(|| format!("loading the BPF program for {device}"))?;
    if skel.maps.params.value_size() as usize != size_of::<Params>() {
        bail!("the BPF program and mousecurve_core::engine::Params differ in size");
    }
    skel.maps.params.update(&0u32.to_ne_bytes(), Params::pass_through().bytes(), MapFlags::ANY)?;
    let mut link = skel.maps.mousecurve.attach_struct_ops().with_context(|| format!("attaching to {device}"))?;

    open_pin_root()?;
    let user = session::seat_user();
    let directory = engine::pin_directory(device);
    let pinned = (|| -> anyhow::Result<()> {
        fs::create_dir(&directory)?;
        set_mode(&directory, 0o755)?;
        link.pin(directory.join("link"))?;
        skel.maps.params.pin(directory.join("params"))?;
        skel.maps.stats.pin(directory.join("stats"))?;
        session::give(&directory, user.as_ref())?;
        Ok(())
    })();
    if let Err(error) = pinned {
        let _ = fs::remove_dir_all(&directory);
        return Err(error.context(format!("pinning {}", directory.display())));
    }
    info!("attached to {device} ({})", engine::identity(device).map(|identity| identity.name).unwrap_or_default());
    if let Some(user) = &user {
        session::start_service(user);
    }
    Ok(())
}

pub fn detach(device: &str) -> anyhow::Result<()> {
    let directory = engine::pin_directory(device);
    match fs::remove_dir_all(&directory) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("removing {}", directory.display()))
        }
        _ => Ok(()),
    }
}
