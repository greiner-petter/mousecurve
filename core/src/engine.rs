mod params;

use crate::config::{Config, MouseIdentity};
use anyhow::{Context, bail};
use bytemuck::Zeroable;
use libbpf_rs::libbpf_sys::BPF_F_RDONLY;
use libbpf_rs::{MapCore, MapFlags, MapHandle};
use serde::Serialize;
use std::fmt;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub use params::{
    Filter, MAX_MICE, MouseId, MouseParams, NORM_STEPS, Params, Stats, TABLE_ENTRIES, TABLE_STEPS, table_speeds,
};

pub const PIN_ROOT: &str = "/sys/fs/bpf/mousecurve";
/// Every mouse shares these three maps.
pub const PARAMS_PIN: &str = "/sys/fs/bpf/mousecurve/params";
pub const MICE_PIN: &str = "/sys/fs/bpf/mousecurve/mice";
pub const STATS_PIN: &str = "/sys/fs/bpf/mousecurve/stats";
/// Holds one link per attached mouse.
pub const LINKS: &str = "/sys/fs/bpf/mousecurve/links";
pub const HID_DEVICES: &str = "/sys/bus/hid/devices";
const KERNEL_BTF: &str = "/sys/kernel/btf/vmlinux";
const OPS_TYPE: &[u8] = b"\0hid_bpf_ops\0";
const KEY: [u8; 4] = [0; 4];

// From linux/input-event-codes.h.
const REL_X: usize = 0;
const REL_Y: usize = 1;
const INPUT_PROP_POINTER: usize = 0;
const BTN_TOOL_FINGER: usize = 0x145;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mouse {
    pub device: String,
    #[serde(flatten)]
    pub identity: MouseIdentity,
}

fn uevent_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=')).map(str::to_owned)
}

fn inputs(device: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(device.join("input")).into_iter().flatten().flatten().map(|entry| entry.path())
}

/// Sysfs writes these sets as 64-bit hexadecimal words, the highest first.
fn has_bit(set: &Path, bit: usize) -> bool {
    fs::read_to_string(set)
        .ok()
        .and_then(|words| u64::from_str_radix(words.split_whitespace().rev().nth(bit / 64)?, 16).ok())
        .is_some_and(|word| word >> (bit % 64) & 1 == 1)
}

fn moves_relatively(input: &Path) -> bool {
    let relative = input.join("capabilities/rel");
    has_bit(&relative, REL_X) && has_bit(&relative, REL_Y)
}

fn input_name(device: &Path) -> Option<String> {
    let input = inputs(device).find(|path| moves_relatively(path))?;
    Some(fs::read_to_string(input.join("name")).ok()?.trim_end().to_owned())
}

/// Whether the kernel's driver for a HID device, given by its sysfs folder, treats it as a trackpad. The device's
/// reports do not tell: many trackpads declare a mouse too, as a fallback.
pub fn is_trackpad(device: &Path) -> bool {
    inputs(device).any(|input| {
        has_bit(&input.join("capabilities/key"), BTN_TOOL_FINGER)
            && has_bit(&input.join("properties"), INPUT_PROP_POINTER)
    })
}

/// The name matches the input device's, which is what the settings file has always stored.
pub fn identity(device: &str) -> anyhow::Result<MouseIdentity> {
    let path = Path::new(HID_DEVICES).join(device);
    let uevent = fs::read_to_string(path.join("uevent")).with_context(|| format!("reading {device}"))?;
    let id = uevent_value(&uevent, "HID_ID").with_context(|| format!("{device} has no HID_ID"))?;
    let mut parts = id.split(':').skip(1).map(|part| u32::from_str_radix(part, 16).unwrap_or_default() as u16);
    let (vendor, product) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let name = input_name(&path).or_else(|| uevent_value(&uevent, "HID_NAME")).unwrap_or_default();
    Ok(MouseIdentity { name, vendor, product })
}

/// bpffs refuses names with dots, which HID device names have before their id.
pub fn link(device: &str) -> PathBuf {
    Path::new(LINKS).join(device.replace('.', "_"))
}

pub fn attached() -> Vec<Mouse> {
    let Ok(entries) = fs::read_dir(LINKS) else { return Vec::new() };
    let mut mice: Vec<Mouse> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| name.replace('_', "."))
        .map(|device| Mouse { identity: identity(&device).unwrap_or_default(), device })
        .collect();
    mice.sort_by(|a, b| a.device.cmp(&b.device));
    mice
}

#[derive(Debug)]
pub struct NotAtSeat;

impl fmt::Display for NotAtSeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("someone else is using this computer; your curve comes back when you switch back")
    }
}

impl std::error::Error for NotAtSeat {}

/// The engine gives the maps to the user at the seat; root reaches them anyway.
fn ensure_at_seat(path: &Path) -> anyhow::Result<()> {
    let owner = fs::metadata(path).with_context(|| format!("reading {}", path.display()))?.uid();
    // /proc/self belongs to the effective user, which saves a libc call.
    let me = fs::metadata("/proc/self").context("reading /proc/self")?.uid();
    if me != 0 && me != owner {
        return Err(NotAtSeat.into());
    }
    Ok(())
}

fn open(pin: &str, value_size: usize, flags: u32) -> anyhow::Result<MapHandle> {
    ensure_at_seat(Path::new(pin))?;
    let map = MapHandle::from_pinned_path_with_file_flags(pin, flags).with_context(|| format!("opening {pin}"))?;
    if map.value_size() as usize != value_size {
        bail!("the running engine is a different version; run `sudo /usr/lib/udev/mousecurve-engine attach-all`");
    }
    Ok(map)
}

fn open_params() -> anyhow::Result<MapHandle> {
    open(PARAMS_PIN, size_of::<Params>(), 0)
}

fn write(params: &Params, mice: &[(MouseId, MouseParams)]) -> anyhow::Result<()> {
    let map = open(MICE_PIN, size_of::<MouseParams>(), 0)?;
    for (id, mouse) in mice {
        map.update(bytemuck::bytes_of(id), bytemuck::bytes_of(mouse), MapFlags::ANY).context("updating the mice")?;
    }
    let stale: Vec<_> =
        map.keys().filter(|key| !mice.iter().any(|(id, _)| bytemuck::bytes_of(id) == key.as_slice())).collect();
    for key in stale {
        map.delete(&key).context("updating the mice")?;
    }
    open_params()?.update(&KEY, bytemuck::bytes_of(params), MapFlags::ANY).context("updating the curve")
}

/// Returns how many mice are attached. Mice that connect later use the curve too.
pub fn apply(config: &Config) -> anyhow::Result<usize> {
    if !Path::new(PARAMS_PIN).exists() {
        return Ok(0);
    }
    let mut mice: Vec<(MouseId, MouseParams)> = Vec::new();
    for mouse in &config.mice {
        let id = MouseId::from(&mouse.identity);
        // As in Config::mouse, the first entry for a mouse counts.
        if !mice.iter().any(|(other, _)| *other == id) {
            mice.push((id, mouse.into()));
        }
    }
    write(&Params::new(&config.curve, config.active), &mice)?;
    Ok(attached().len())
}

pub fn switch_off() -> anyhow::Result<()> {
    write(&Params::zeroed(), &[])
}

pub fn reachable() -> anyhow::Result<()> {
    open_params().map(drop)
}

pub fn stats() -> anyhow::Result<Stats> {
    let map = open(STATS_PIN, size_of::<Stats>(), BPF_F_RDONLY)?;
    let value = map.lookup(&KEY, MapFlags::ANY)?.context("the stats map is empty")?;
    Ok(bytemuck::pod_read_unaligned(&value))
}

pub fn supported() -> bool {
    fs::read(KERNEL_BTF).is_ok_and(|btf| btf.windows(OPS_TYPE.len()).any(|window| window == OPS_TYPE))
}
