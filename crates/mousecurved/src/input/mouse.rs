use super::poller::set_nonblocking;
use super::twin::{PHYS_PREFIX, Twin};
use evdev::raw_stream::RawDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode, SynchronizationCode};
use mousecurve_core::{Motion, Pipeline};
use mousecurve_dbus::DeviceInfo;
use mousecurve_profile::{DeviceIdentity, Settings};
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Mouse {
    node: PathBuf,
    identity: DeviceIdentity,
    device: RawDevice,
    twin: Option<Twin>,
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

fn node_name(node: &Path) -> &str {
    node.file_name().and_then(|n| n.to_str()).unwrap_or_default()
}

fn moves_relatively(device: &RawDevice) -> bool {
    device
        .supported_relative_axes()
        .is_some_and(|axes| axes.contains(RelativeAxisCode::REL_X) && axes.contains(RelativeAxisCode::REL_Y))
}

impl Mouse {
    pub fn open(node: &Path) -> io::Result<Opened> {
        let device = RawDevice::open(node)?;
        let is_twin = device.physical_path().is_some_and(|phys| phys.starts_with(PHYS_PREFIX));
        if is_twin || !moves_relatively(&device) {
            return Ok(Opened::Ignored);
        }
        set_nonblocking(device.as_raw_fd())?;
        let id = device.input_id();
        let identity = DeviceIdentity {
            vendor: id.vendor(),
            product: id.product(),
            name: device.name().unwrap_or_default().to_owned(),
        };
        Ok(Opened::Mouse(Box::new(Self {
            node: node.to_path_buf(),
            identity,
            device,
            twin: None,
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

    pub fn info(&self) -> DeviceInfo {
        DeviceInfo {
            id: node_name(&self.node).to_owned(),
            vendor: self.identity.vendor,
            product: self.identity.product,
            name: self.identity.name.clone(),
            grabbed: self.twin.is_some(),
            virtual_node: self.twin.as_ref().map(|t| t.node().to_owned()).unwrap_or_default(),
        }
    }

    pub fn configure(&mut self, settings: &Settings) -> io::Result<()> {
        match settings.resolve(&self.identity) {
            Some(resolved) if !resolved.config.disabled => {
                self.pipeline = Some(Pipeline::new(resolved.profile, &resolved.config.timing));
                self.engage()
            }
            _ => {
                self.release();
                Ok(())
            }
        }
    }

    fn engage(&mut self) -> io::Result<()> {
        if self.twin.is_some() {
            return Ok(());
        }
        let twin = Twin::mirror(&self.device, node_name(&self.node))?;
        self.device.grab()?;
        self.twin = Some(twin);
        self.pressed = AttributeSet::new();
        self.frame = Frame::default();
        Ok(())
    }

    pub fn release(&mut self) {
        if self.twin.take().is_some() {
            let _ = self.device.ungrab();
        }
        self.pipeline = None;
    }

    pub fn pump(&mut self, mut on_motion: impl FnMut(&str, Motion)) -> io::Result<()> {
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
                    on_motion(node_name(&self.node), motion);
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
            (EventType::KEY, code) => {
                if event.value() == 0 {
                    self.pressed.remove(KeyCode::new(code));
                } else {
                    self.pressed.insert(KeyCode::new(code));
                }
                self.frame.passthrough.push(event);
                Ok(None)
            }
            _ => {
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
            (Some(pipeline), counts) => Some(pipeline.process(counts, elapsed_ms)),
        };
        let mut events = frame.passthrough;
        if let Some(motion) = motion {
            let (dx, dy) = motion.counts;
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

impl AsRawFd for Mouse {
    fn as_raw_fd(&self) -> RawFd {
        self.device.as_raw_fd()
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        self.release();
    }
}
