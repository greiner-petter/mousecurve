use evdev::raw_stream::RawDevice;
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, InputEvent, InputId, PropType};
use std::io;
use std::os::fd::AsFd;
use std::path::Path;

const NAME_PREFIX: &str = "mousecurve: ";
const MAX_NAME_BYTES: usize = 79;

pub struct Twin {
    device: VirtualDevice,
    node: String,
}

fn twin_name(source_name: &str) -> String {
    let mut name = format!("{NAME_PREFIX}{source_name}");
    while name.len() > MAX_NAME_BYTES {
        name.pop();
    }
    name
}

/// Not by a phys tag: evdev 0.13 encodes UI_SET_PHYS with the wrong size and the kernel rejects it.
pub fn is_twin(device: &RawDevice, node: &Path) -> bool {
    let named = device.name().is_some_and(|name| name.starts_with(NAME_PREFIX));
    let virtual_device = node.file_name().is_some_and(|event| {
        Path::new("/sys/class/input")
            .join(event)
            .canonicalize()
            .is_ok_and(|sysfs| sysfs.starts_with("/sys/devices/virtual"))
    });
    named && virtual_device
}

impl Twin {
    pub fn mirror(source: &RawDevice) -> io::Result<Self> {
        let id = source.input_id();
        let name = twin_name(source.name().unwrap_or("mouse"));
        let mut properties = AttributeSet::<PropType>::new();
        properties.insert(PropType::POINTER);
        let mut builder = VirtualDevice::builder()?
            .name(&name)
            .input_id(InputId::new(id.bus_type(), id.vendor(), id.product(), id.version()))
            .with_properties(&properties)?;
        if let Some(keys) = source.supported_keys() {
            builder = builder.with_keys(keys)?;
        }
        if let Some(axes) = source.supported_relative_axes() {
            builder = builder.with_relative_axes(axes)?;
        }
        if let Some(misc) = source.misc_properties() {
            builder = builder.with_msc(misc)?;
        }
        let mut device = builder.build()?;
        let node = device
            .enumerate_dev_nodes_blocking()?
            .filter_map(Result::ok)
            .find_map(|path| path.file_name()?.to_str().filter(|n| n.starts_with("event")).map(str::to_owned))
            .unwrap_or_default();
        Ok(Self { device, node })
    }

    pub fn node(&self) -> &str {
        &self.node
    }

    pub fn emit(&self, events: &[InputEvent]) -> io::Result<()> {
        // SAFETY: InputEvent is a transparent wrapper around the kernel's input_event.
        let bytes = unsafe { std::slice::from_raw_parts(events.as_ptr().cast::<u8>(), size_of_val(events)) };
        let written = nix::unistd::write(self.device.as_fd(), bytes)?;
        if written == bytes.len() { Ok(()) } else { Err(io::Error::other("the virtual mouse took part of a report")) }
    }
}
