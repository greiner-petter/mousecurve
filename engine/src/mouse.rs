use super::twin::{Twin, is_twin};
use evdev::raw_stream::RawDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode, SynchronizationCode};
use glam::IVec2;
use mousecurve_core::accel::{DeviceTiming, Motion, Pipeline, Profile};
use mousecurve_core::config::{Config, MouseIdentity};
use mousecurve_core::ipc;
use nix::errno::Errno;
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use nix::libc;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

nix::ioctl_write_ptr!(set_clock_id, b'E', 0xa0, libc::c_int);

pub struct Mouse {
    node: PathBuf,
    identity: MouseIdentity,
    device: RawDevice,
    twin: Option<Twin>,
    held_elsewhere: bool,
    pipeline: Option<Pipeline>,
    motion: IVec2,
    incoming: Vec<InputEvent>,
    outgoing: Vec<InputEvent>,
    last_report: Option<SystemTime>,
    dropped: bool,
    pressed: AttributeSet<KeyCode>,
}

fn moves_relatively(device: &RawDevice) -> bool {
    device
        .supported_relative_axes()
        .is_some_and(|axes| axes.contains(RelativeAxisCode::REL_X) && axes.contains(RelativeAxisCode::REL_Y))
}

fn report_end() -> InputEvent {
    InputEvent::new(EventType::SYNCHRONIZATION.0, SynchronizationCode::SYN_REPORT.0, 0)
}

impl Mouse {
    pub fn open(node: &Path) -> io::Result<Option<Self>> {
        let device = RawDevice::open(node)?;
        if is_twin(&device, node) || !moves_relatively(&device) {
            return Ok(None);
        }
        let flags = OFlag::from_bits_truncate(fcntl(&device, FcntlArg::F_GETFL)?);
        fcntl(&device, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK))?;
        // SAFETY: EVIOCSCLOCKID reads one c_int through the pointer, which outlives the call.
        unsafe { set_clock_id(device.as_raw_fd(), &libc::CLOCK_MONOTONIC) }?;
        let id = device.input_id();
        let identity = MouseIdentity {
            vendor: id.vendor(),
            product: id.product(),
            name: device.name().unwrap_or_default().to_owned(),
        };
        Ok(Some(Self {
            node: node.to_path_buf(),
            identity,
            device,
            twin: None,
            held_elsewhere: false,
            pipeline: None,
            motion: IVec2::ZERO,
            incoming: Vec::new(),
            outgoing: Vec::new(),
            last_report: None,
            dropped: false,
            pressed: AttributeSet::new(),
        }))
    }

    pub fn engaged(&self) -> bool {
        self.twin.is_some()
    }

    pub fn node(&self) -> &Path {
        &self.node
    }

    pub fn info(&self) -> ipc::Mouse {
        ipc::Mouse {
            vendor: self.identity.vendor,
            product: self.identity.product,
            name: self.identity.name.clone(),
            accelerated: self.twin.is_some(),
            held_elsewhere: self.held_elsewhere,
        }
    }

    pub fn configure(&mut self, config: &Config) -> io::Result<()> {
        let mouse = config.mouse(&self.identity);
        if mouse.is_some_and(|mouse| !mouse.enabled) {
            self.release();
            return Ok(());
        }
        let default_timing = DeviceTiming::default();
        let timing = mouse.map_or(&default_timing, |mouse| &mouse.timing);
        let pass_through = Profile::default();
        let curve = if config.active { &config.curve } else { &pass_through };
        self.pipeline = Some(Pipeline::new(curve, timing));
        self.engage()
    }

    fn engage(&mut self) -> io::Result<()> {
        if self.twin.is_some() {
            return Ok(());
        }
        let grabbed = self.device.grab();
        self.held_elsewhere = grabbed.as_ref().is_err_and(|error| error.raw_os_error() == Some(Errno::EBUSY as i32));
        grabbed?;
        let twin = Twin::mirror(&self.device).inspect_err(|_| {
            let _ = self.device.ungrab();
        })?;
        while self.device.fetch_events().is_ok_and(|events| events.count() > 0) {}
        self.last_report = None;
        self.dropped = false;
        self.twin = Some(twin);
        self.pressed = AttributeSet::new();
        self.reset_report();
        Ok(())
    }

    fn reset_report(&mut self) {
        self.motion = IVec2::ZERO;
        self.outgoing.clear();
    }

    pub fn release(&mut self) {
        if self.twin.take().is_some() {
            let _ = self.device.ungrab();
        }
        self.held_elsewhere = false;
        self.pipeline = None;
    }

    pub fn pump(&mut self, mut on_motion: impl FnMut(Motion)) -> io::Result<()> {
        let mut incoming = std::mem::take(&mut self.incoming);
        match self.device.fetch_events() {
            Ok(events) => incoming.extend(events),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
        let result = incoming.drain(..).try_for_each(|event| {
            if let Some(motion) = self.handle(event)? {
                on_motion(motion);
            }
            Ok(())
        });
        self.incoming = incoming;
        result
    }

    fn handle(&mut self, event: InputEvent) -> io::Result<Option<Motion>> {
        if self.twin.is_none() {
            return Ok(None);
        }
        match (event.event_type(), event.code()) {
            (EventType::SYNCHRONIZATION, code) if code == SynchronizationCode::SYN_DROPPED.0 => {
                self.dropped = true;
                self.reset_report();
                Ok(None)
            }
            (EventType::SYNCHRONIZATION, code) if code == SynchronizationCode::SYN_REPORT.0 => {
                if self.dropped {
                    self.dropped = false;
                    self.reset_report();
                    self.resync_buttons()?;
                    return Ok(None);
                }
                self.flush(event.timestamp())
            }
            _ if self.dropped => Ok(None),
            (EventType::RELATIVE, code) if code == RelativeAxisCode::REL_X.0 => {
                self.motion.x = self.motion.x.saturating_add(event.value());
                Ok(None)
            }
            (EventType::RELATIVE, code) if code == RelativeAxisCode::REL_Y.0 => {
                self.motion.y = self.motion.y.saturating_add(event.value());
                Ok(None)
            }
            (event_type, code) => {
                if event_type == EventType::KEY {
                    if event.value() == 0 {
                        self.pressed.remove(KeyCode::new(code));
                    } else {
                        self.pressed.insert(KeyCode::new(code));
                    }
                }
                self.outgoing.push(event);
                Ok(None)
            }
        }
    }

    fn flush(&mut self, timestamp: SystemTime) -> io::Result<Option<Motion>> {
        let elapsed_ms = self
            .last_report
            .and_then(|last| timestamp.duration_since(last).ok())
            .map_or(f64::MAX, |d| d.as_secs_f64() * 1000.0);
        self.last_report = Some(timestamp);
        let motion = match &mut self.pipeline {
            Some(pipeline) if self.motion != IVec2::ZERO => Some(pipeline.process(self.motion, elapsed_ms)),
            _ => None,
        };
        self.motion = IVec2::ZERO;
        if let Some(motion) = motion {
            for (axis, value) in
                [(RelativeAxisCode::REL_X, motion.counts.x), (RelativeAxisCode::REL_Y, motion.counts.y)]
            {
                if value != 0 {
                    self.outgoing.push(InputEvent::new(EventType::RELATIVE.0, axis.0, value));
                }
            }
        }
        let result = match &self.twin {
            Some(twin) if !self.outgoing.is_empty() => {
                self.outgoing.push(report_end());
                twin.emit(&self.outgoing)
            }
            _ => Ok(()),
        };
        self.outgoing.clear();
        result.map(|()| motion)
    }

    fn resync_buttons(&mut self) -> io::Result<()> {
        let actual = self.device.get_key_state()?;
        let mut events = Vec::new();
        for key in self.pressed.iter().filter(|key| !actual.contains(*key)) {
            events.push(InputEvent::new(EventType::KEY.0, key.code(), 0));
        }
        for key in actual.iter().filter(|key| !self.pressed.contains(*key)) {
            events.push(InputEvent::new(EventType::KEY.0, key.code(), 1));
        }
        self.pressed = actual;
        match &self.twin {
            Some(twin) if !events.is_empty() => {
                events.push(report_end());
                twin.emit(&events)
            }
            _ => Ok(()),
        }
    }
}

impl AsFd for Mouse {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.device.as_fd()
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        self.release();
    }
}
