use crate::{layout, maps, skel};
use anyhow::{Context, bail};
use libbpf_rs::skel::{OpenSkel, SkelBuilder};
use mousecurve_core::engine::{self, HID_DEVICES, MICE_PIN, PARAMS_PIN, STATS_PIN};
use std::fs;
use std::mem::MaybeUninit;
use std::path::Path;

fn hid_id(device: &str) -> anyhow::Result<i32> {
    let suffix = device.rsplit('.').next().unwrap_or_default();
    i32::from_str_radix(suffix, 16).with_context(|| format!("{device} is not a HID device name"))
}

pub fn attach(device: &str) -> anyhow::Result<()> {
    let sysfs = Path::new(HID_DEVICES).join(device);
    // udev sends "bind" once the driver is there, and with it the input devices that name a mouse.
    if !sysfs.join("driver").exists() {
        return Ok(());
    }
    // An earlier "add" can come before the input devices that tell a trackpad from a mouse.
    if engine::is_trackpad(&sysfs) {
        return detach(device);
    }
    let descriptor = fs::read(sysfs.join("report_descriptor")).with_context(|| format!("reading {device}"))?;
    let Some(layout) = layout::find(&descriptor).with_context(|| format!("reading {device}'s reports"))? else {
        return Ok(());
    };
    let identity = engine::identity(&sysfs)?;
    maps::open_folders().context("preparing the BPF folders")?;
    detach(device)?;

    let mut storage = MaybeUninit::uninit();
    let mut open = skel::MousecurveSkelBuilder::default().open(&mut storage).context("opening the BPF object")?;
    open.struct_ops.mousecurve_mut().hid_id = hid_id(device)?;
    let rodata = open.maps.rodata_data.as_deref_mut().context("the BPF object has no .rodata")?;
    rodata.mouse_id = skel::types::mouse_id { vendor: identity.vendor, product: identity.product };
    rodata.layout = layout;
    open.maps.params.set_pin_path(PARAMS_PIN)?;
    open.maps.mice.set_pin_path(MICE_PIN)?;
    open.maps.stats.set_pin_path(STATS_PIN)?;
    let mut skel = open.load().with_context(|| format!("loading the BPF program for {device}"))?;
    let mut link = skel.maps.mousecurve.attach_struct_ops().with_context(|| format!("attaching to {device}"))?;
    let pin = engine::link(device);
    link.pin(&pin).with_context(|| format!("pinning {}", pin.display()))?;
    eprintln!("attached to {device} ({})", identity.name);
    maps::hand_over()
}

// After an upgrade, the pinned maps and programs are still the old version's.
pub fn attach_all() -> anyhow::Result<()> {
    maps::remove()?;
    let mut failed = false;
    for entry in fs::read_dir(HID_DEVICES)?.flatten() {
        if let Err(error) = attach(&entry.file_name().to_string_lossy()) {
            eprintln!("{error:#}");
            failed = true;
        }
    }
    if failed {
        bail!("some mice failed");
    }
    Ok(())
}

pub fn detach(device: &str) -> anyhow::Result<()> {
    let pin = engine::link(device);
    maps::ignore_missing(fs::remove_file(&pin)).with_context(|| format!("removing {}", pin.display()))
}
