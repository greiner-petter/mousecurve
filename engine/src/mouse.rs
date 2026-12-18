use super::twin::{Twin, is_twin};
use evdev::raw_stream::RawDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode, SynchronizationCode};
use glam::IVec2;
use mousecurve_core::accel::{DeviceTiming, Motion, Pipeline};
use mousecurve_core::config::{Config, MouseIdentity};
use mousecurve_core::ipc;
use nix::errno::Errno;
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Mouse {
    node: PathBuf,
    identity: MouseIdentity,
    device: RawDevice,
    twin: Option<Twin>,
    held_elsewhere: bool,
    pipeline: Option<Pipeline>,
    frame: Frame,
    last_report: Option<SystemTime>,
    dropped: bool,
    pressed: AttributeSet<KeyCode>,
}

#[derive(Default)]
struct Frame {
    dx: i32,
    dy: i32,
    passthrough: Vec<InputEvent>,
}

pub enum Opened {
    Mouse(Box<Mouse>),
    Ignored,
}

fn moves_relatively(device: &RawDevice) -> bool {
    device
        .supported_relative_axes()
        .is_some_and(|axes| axes.contains(RelativeAxisCode::REL_X) && axes.contains(RelativeAxisCode::REL_Y))
}

impl Mouse {
    pub fn open(node: &Path) -> io::Result<Opened> {
        let device = RawDevice::open(node)?;
        if is_twin(&device, node) || !moves_relatively(&device) {
            return Ok(Opened::Ignored);
        }
        let flags = OFlag::from_bits_truncate(fcntl(&device, FcntlArg::F_GETFL)?);
        fcntl(&device, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK))?;
        let id = device.input_id();
        let identity = MouseIdentity {
            vendor: id.vendor(),
            product: id.product(),
            name: device.name().unwrap_or_default().to_owned(),
        };
        Ok(Opened::Mouse(Box::new(Self {
            node: node.to_path_buf(),
            identity,
            device,
            twin: None,
            held_elsewhere: false,
            pipeline: None,
            frame: Frame::default(),
            last_report: None,
            dropped: false,
            pressed: AttributeSet::new(),
        })))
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
            virtual_node: self.twin.as_ref().map(|t| t.node().to_owned()).unwrap_or_default(),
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
        self.pipeline = Some(Pipeline::new(&config.curve, timing));
        self.engage()
    }

    fn engage(&mut self) -> io::Result<()> {
        if self.twin.is_some() {
            return Ok(());
        }
        let twin = Twin::mirror(&self.device)?;
        let grabbed = self.device.grab();
        self.held_elsewhere = grabbed.as_ref().is_err_and(|error| error.raw_os_error() == Some(Errno::EBUSY as i32));
        grabbed?;
        self.twin = Some(twin);
        self.pressed = AttributeSet::new();
        self.frame = Frame::default();
        Ok(())
    }

    pub fn release(&mut self) {
        if self.twin.take().is_some() {
            let _ = self.device.ungrab();
        }
        self.held_elsewhere = false;
        self.pipeline = None;
    }

    pub fn pump(&mut self, mut on_motion: impl FnMut(Motion)) -> io::Result<()> {
        loop {
            let events: Vec<InputEvent> = match self.device.fetch_events() {
                Ok(events) => events.collect(),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) => return Err(error),
            };
            if events.is_empty() {
                return Ok(());
            }
            for event in events {
                if let Some(motion) = self.handle(event)? {
                    on_motion(motion);
                }
            }
        }
    }

    fn handle(&mut self, event: InputEvent) -> io::Result<Option<Motion>> {
        if self.twin.is_none() {
            return Ok(None);
        }
        match (event.event_type(), event.code()) {
            (EventType::SYNCHRONIZATION, code) if code == SynchronizationCode::SYN_DROPPED.0 => {
                self.dropped = true;
                self.frame = Frame::default();
                Ok(None)
            }
            (EventType::SYNCHRONIZATION, code) if code == SynchronizationCode::SYN_REPORT.0 => {
                if self.dropped {
                    self.dropped = false;
                    self.frame = Frame::default();
                    self.resync_buttons()?;
                    return Ok(None);
                }
                self.flush(event.timestamp())
            }
            _ if self.dropped => Ok(None),
            (EventType::RELATIVE, code) if code == RelativeAxisCode::REL_X.0 => {
                self.frame.dx = self.frame.dx.saturating_add(event.value());
                Ok(None)
            }
            (EventType::RELATIVE, code) if code == RelativeAxisCode::REL_Y.0 => {
                self.frame.dy = self.frame.dy.saturating_add(event.value());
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
                self.frame.passthrough.push(event);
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
        let frame = std::mem::take(&mut self.frame);
        let motion = match (&mut self.pipeline, (frame.dx, frame.dy)) {
            (_, (0, 0)) | (None, _) => None,
            (Some(pipeline), (dx, dy)) => Some(pipeline.process(IVec2::new(dx, dy), elapsed_ms)),
        };
        let mut events = frame.passthrough;
        if let Some(motion) = motion {
            let IVec2 { x: dx, y: dy } = motion.counts;
            if dx != 0 {
                events.push(InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_X.0, dx));
            }
            if dy != 0 {
                events.push(InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_Y.0, dy));
            }
        }
        if !events.is_empty()
            && let Some(twin) = self.twin.as_mut()
        {
            twin.emit(&events)?;
        }
        Ok(motion)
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
        match self.twin.as_mut() {
            Some(twin) if !events.is_empty() => twin.emit(&events),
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
