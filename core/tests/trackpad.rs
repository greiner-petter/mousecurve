use mousecurve_core::engine::is_trackpad;
use std::fs;
use std::path::Path;

/// Bits that the kernel's drivers set, as sysfs writes them: BTN_TOOL_FINGER is bit 5 of the sixth word from the end.
const TOUCH_KEYS: &str = "e520 10000 0 0 0 0\n";
const MOUSE_KEYS: &str = "1f0000 0 0 0 0\n";

fn input(device: &Path, name: &str, keys: &str, properties: &str) {
    let input = device.join("input").join(name);
    fs::create_dir_all(input.join("capabilities")).unwrap();
    fs::write(input.join("capabilities/key"), keys).unwrap();
    fs::write(input.join("properties"), properties).unwrap();
}

#[test]
fn a_trackpad_is_one_even_with_a_mouse_beside_it() {
    let device = tempfile::tempdir().unwrap();
    input(device.path(), "input7", MOUSE_KEYS, "0\n");
    assert!(!is_trackpad(device.path()));
    input(device.path(), "input8", TOUCH_KEYS, "5\n");
    assert!(is_trackpad(device.path()));
}

#[test]
fn touchscreens_and_missing_inputs_are_not_trackpads() {
    let device = tempfile::tempdir().unwrap();
    assert!(!is_trackpad(device.path()));
    input(device.path(), "input9", TOUCH_KEYS, "2\n");
    assert!(!is_trackpad(device.path()));
}
