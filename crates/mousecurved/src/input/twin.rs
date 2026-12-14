use evdev::raw_stream::RawDevice;
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, InputEvent, InputId, PropType};
use std::ffi::CString;
use std::io;

pub const PHYS_PREFIX: &str = "mousecurve/";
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

impl Twin {
    pub fn mirror(source: &RawDevice, source_node: &str) -> io::Result<Self> {
        let id = source.input_id();
        let name = twin_name(source.name().unwrap_or("mouse"));
        let phys = CString::new(format!("{PHYS_PREFIX}{source_node}")).map_err(io::Error::other)?;
        let mut properties = AttributeSet::<PropType>::new();
        properties.insert(PropType::POINTER);
        let mut builder = VirtualDevice::builder()?
            .name(&name)
            .input_id(InputId::new(id.bus_type(), id.vendor(), id.product(), id.version()))
            .with_phys(&phys)?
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

    pub fn emit(&mut self, events: &[InputEvent]) -> io::Result<()> {
        self.device.emit(events)
    }
}
