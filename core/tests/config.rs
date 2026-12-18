use mousecurve_core::accel::{AccelArgs, Mode, Profile};
use mousecurve_core::config::{Config, MouseIdentity, MouseSettings};
use std::path::PathBuf;
use tempfile::TempDir;

fn scratch() -> (TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("mousecurve").join("config.toml");
    (directory, path)
}

fn identity(vendor: u16, product: u16, name: &str) -> MouseIdentity {
    MouseIdentity { vendor, product, name: name.into() }
}

#[test]
fn a_missing_file_means_the_defaults() {
    let (_directory, path) = scratch();
    assert_eq!(Config::load(&path).unwrap(), Config::default());
}

#[test]
fn the_file_round_trips() {
    let (_directory, path) = scratch();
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
        mice: vec![MouseSettings {
            identity: identity(1, 2, "Receiver Mouse"),
            enabled: false,
            ..MouseSettings::default()
        }],
        ..Config::default()
    };
    assert!(!config.mouse(&identity(1, 2, "Receiver Mouse")).unwrap().enabled);
    assert!(config.mouse(&identity(1, 2, "Receiver Keyboard")).is_none());
    let any = MouseSettings { identity: identity(1, 2, ""), ..MouseSettings::default() };
    assert!(any.matches(&identity(1, 2, "Whatever")));
}

#[test]
fn the_mouse_table_keeps_its_layout() {
    let mut config = Config::default();
    config.mouse_mut(&identity(0x046d, 0xc08b, "G Pro")).timing.dpi = 1600;
    let text = toml::to_string(&config).unwrap();
    let mouse = &text[text.find("[[mouse]]").unwrap()..];
    assert!(
        mouse.starts_with("[[mouse]]\nname = \"G Pro\"\nvendor = 1133\nproduct = 49291\nenabled = true\ndpi = 1600\n")
    );
}

#[test]
fn acceleration_is_on_unless_the_file_says_off() {
    assert!(Config::default().active);
    assert!(Config::parse("").unwrap().active);
    let off = Config::parse("active = false\n").unwrap();
    assert!(!off.active);
    assert_eq!(Config::parse(&toml::to_string(&off).unwrap()).unwrap(), off);
}
