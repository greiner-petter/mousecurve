use crate::{layout, maps};
use anyhow::Context;
use libbpf_rs::skel::{OpenSkel, SkelBuilder};
use log::info;
use mousecurve_core::engine::{self, HID_DEVICES, MICE_PIN, PARAMS_PIN, STATS_PIN};
use std::fs;
use std::io;
use std::mem::MaybeUninit;
use std::path::Path;

mod skel {
    include!(concat!(env!("OUT_DIR"), "/mousecurve.skel.rs"));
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
    // Detaches because "add" can come while the driver is still creating the input devices that tell.
    if engine::is_trackpad(&sysfs) {
        return detach(device);
    }
    let descriptor = fs::read(sysfs.join("report_descriptor")).with_context(|| format!("reading {device}"))?;
    let Some(layout) = layout::find(&descriptor).with_context(|| format!("reading {device}'s reports"))? else {
        return Ok(());
    };
    let identity = engine::identity(device)?;
    maps::prepare()?;
    detach(device)?;

    let mut storage = MaybeUninit::uninit();
    let mut open = skel::MousecurveSkelBuilder::default().open(&mut storage).context("opening the BPF object")?;
    open.struct_ops.mousecurve_mut().hid_id = hid_id(device)?;
    let rodata = open.maps.rodata_data.as_deref_mut().context("the BPF object has no .rodata")?;
    rodata.mouse_id = skel::types::mouse_id { vendor: identity.vendor, product: identity.product };
    rodata.layout = skel::types::layout {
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
    // libbpf then loads the program with the maps pinned there, after checking that they fit it.
    open.maps.params.set_pin_path(PARAMS_PIN)?;
    open.maps.mice.set_pin_path(MICE_PIN)?;
    open.maps.stats.set_pin_path(STATS_PIN)?;
    let mut skel = open.load().with_context(|| format!("loading the BPF program for {device}"))?;
    let mut link = skel.maps.mousecurve.attach_struct_ops().with_context(|| format!("attaching to {device}"))?;
    let pin = engine::link(device);
    link.pin(&pin).with_context(|| format!("pinning {}", pin.display()))?;
    info!("attached to {device} ({})", identity.name);
    Ok(())
}

pub fn detach(device: &str) -> anyhow::Result<()> {
    let pin = engine::link(device);
    match fs::remove_file(&pin) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("removing {}", pin.display()))
        }
        _ => Ok(()),
    }
}
