use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::PathBuf;

const MOUSE_PROPERTY: &str = "ID_INPUT_MOUSE";

pub enum Change {
    Added(PathBuf),
    Changed(PathBuf),
    Removed(PathBuf),
}

fn is_mouse_node(device: &udev::Device) -> Option<PathBuf> {
    let node = device.devnode()?;
    let is_event_node = node.file_name()?.to_str()?.starts_with("event");
    let is_mouse = device.property_value(MOUSE_PROPERTY).is_some_and(|v| v == "1");
    (is_event_node && is_mouse).then(|| node.to_path_buf())
}

pub fn present_mice() -> io::Result<Vec<PathBuf>> {
    let mut enumerator = udev::Enumerator::new()?;
    enumerator.match_subsystem("input")?;
    enumerator.match_property(MOUSE_PROPERTY, "1")?;
    Ok(enumerator.scan_devices()?.filter_map(|device| is_mouse_node(&device)).collect())
}

pub struct Monitor {
    socket: udev::MonitorSocket,
}

impl Monitor {
    pub fn new() -> io::Result<Self> {
        Ok(Self { socket: udev::MonitorBuilder::new()?.match_subsystem("input")?.listen()? })
    }

    pub fn changes(&self) -> Vec<Change> {
        self.socket
            .iter()
            .filter_map(|event| {
                let node = is_mouse_node(&event.device())?;
                match event.event_type() {
                    udev::EventType::Add => Some(Change::Added(node)),
                    udev::EventType::Change => Some(Change::Changed(node)),
                    udev::EventType::Remove => Some(Change::Removed(node)),
                    _ => None,
                }
            })
            .collect()
    }
}

impl AsFd for Monitor {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }
}
