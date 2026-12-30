use crate::config::MouseIdentity;
use anyhow::Context;
use std::fs;
use std::path::{Path, PathBuf};

pub const HID_DEVICES: &str = "/sys/bus/hid/devices";

// From linux/input-event-codes.h.
const REL_X: usize = 0;
const REL_Y: usize = 1;
const INPUT_PROP_POINTER: usize = 0;
const BTN_TOOL_FINGER: usize = 0x145;

fn uevent_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=')).map(str::to_owned)
}

fn inputs(device: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(device.join("input")).into_iter().flatten().flatten().map(|entry| entry.path())
}

// Sysfs writes these sets as 64-bit hexadecimal words, the highest first.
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

pub fn is_mouse(device: &Path) -> bool {
    inputs(device).any(|input| moves_relatively(&input))
}

fn input_name(device: &Path) -> Option<String> {
    let input = inputs(device).find(|path| moves_relatively(path))?;
    Some(fs::read_to_string(input.join("name")).ok()?.trim_end().to_owned())
}

// The report descriptor does not tell: many trackpads declare a mouse too, as a fallback.
pub fn is_trackpad(device: &Path) -> bool {
    inputs(device).any(|input| {
        has_bit(&input.join("capabilities/key"), BTN_TOOL_FINGER)
            && has_bit(&input.join("properties"), INPUT_PROP_POINTER)
    })
}

// Settings files store the input device's name, which can differ from HID_NAME.
pub fn identity(device: &Path) -> anyhow::Result<MouseIdentity> {
    let uevent = fs::read_to_string(device.join("uevent")).with_context(|| format!("reading {}", device.display()))?;
    let id = uevent_value(&uevent, "HID_ID").with_context(|| format!("{} has no HID_ID", device.display()))?;
    let mut parts = id.split(':').skip(1).map(|part| u32::from_str_radix(part, 16).unwrap_or_default() as u16);
    let (vendor, product) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let name = input_name(device).or_else(|| uevent_value(&uevent, "HID_NAME")).unwrap_or_default();
    Ok(MouseIdentity { name, vendor, product })
}
