use crate::accel::{AccelArgs, Mode, Profile};
use crate::config::{Config, MouseIdentity, MouseSettings};
use std::path::PathBuf;

fn scratch(test: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("mousecurve-test-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    directory.join("config.toml")
}

fn identity(vendor: u16, product: u16, name: &str) -> MouseIdentity {
    MouseIdentity { vendor, product, name: name.into() }
}

#[test]
fn a_missing_file_means_the_defaults() {
    assert_eq!(Config::load(&scratch("missing")).unwrap(), Config::default());
}

#[test]
fn the_file_round_trips() {
    let path = scratch("round-trip");
    let mut config = Config {
        curve: Profile { accel_x: AccelArgs { mode: Mode::Natural, ..AccelArgs::default() }, ..Profile::default() },
        ..Config::default()
    };
    config.mouse_mut(&identity(0x046d, 0xc08b, "G Pro")).timing.dpi = 1600;
    config.save(&path).unwrap();
    assert_eq!(Config::load(&path).unwrap(), config);
}

#[test]
fn invalid_curves_are_rejected() {
    let text = "[curve.accel_x]\nmode = \"classic\"\nexponent_classic = 0.5\n";
    assert!(Config::parse(text).is_err());
}

#[test]
fn mouse_settings_match_by_id_and_name() {
    let config = Config {
        mice: vec![MouseSettings { enabled: false, ..MouseSettings::for_mouse(&identity(1, 2, "Receiver Mouse")) }],
        ..Config::default()
    };
    assert!(!config.mouse(&identity(1, 2, "Receiver Mouse")).unwrap().enabled);
    assert!(config.mouse(&identity(1, 2, "Receiver Keyboard")).is_none());
    let any = MouseSettings { name: String::new(), vendor: 1, product: 2, ..MouseSettings::default() };
    assert!(any.matches(&identity(1, 2, "Whatever")));
}
