use mousecurve::accel::{AccelArgs, Mode, Profile};
use mousecurve::config::{self, MouseIdentity, MouseSettings, Paths, Settings, profiles};
use std::fs;
use std::path::PathBuf;

fn scratch(test: &str) -> Paths {
    let directory: PathBuf = std::env::temp_dir().join(format!("mousecurve-test-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    Paths::at(directory)
}

fn identity(vendor: u16, product: u16, name: &str) -> MouseIdentity {
    MouseIdentity { vendor, product, name: name.into() }
}

#[test]
fn first_run_creates_an_active_default_profile() {
    let paths = scratch("first-run");
    config::prepare(&paths).unwrap();
    assert_eq!(profiles::list(&paths.profiles).unwrap(), ["Default"]);
    let (settings, profile) = config::load_active(&paths).unwrap();
    assert_eq!(settings.profile, "Default");
    assert_eq!(profile.name, "Default");
}

#[test]
fn profiles_round_trip_through_their_files() {
    let paths = scratch("round-trip");
    config::prepare(&paths).unwrap();
    let fast = Profile {
        name: "Fast".into(),
        accel_x: AccelArgs { mode: Mode::Natural, ..AccelArgs::default() },
        ..Profile::default()
    };
    profiles::save(&paths.profiles, &fast).unwrap();
    assert_eq!(profiles::load(&paths.profiles, "Fast").unwrap(), fast);
    assert_eq!(profiles::list(&paths.profiles).unwrap(), ["Default", "Fast"]);
}

#[test]
fn activating_switches_every_mouse_to_the_profile() {
    let paths = scratch("activate");
    config::prepare(&paths).unwrap();
    profiles::save(&paths.profiles, &Profile { name: "Gaming".into(), ..Profile::default() }).unwrap();
    config::activate(&paths, "Gaming").unwrap();
    assert_eq!(config::load_active(&paths).unwrap().1.name, "Gaming");
    assert!(config::activate(&paths, "Missing").is_err());
}

#[test]
fn rename_refuses_to_overwrite() {
    let paths = scratch("rename");
    config::prepare(&paths).unwrap();
    profiles::save(&paths.profiles, &Profile { name: "Other".into(), ..Profile::default() }).unwrap();
    assert!(profiles::rename(&paths.profiles, "Default", "Other").is_err());
    profiles::rename(&paths.profiles, "Default", "Desk").unwrap();
    assert_eq!(profiles::list(&paths.profiles).unwrap(), ["Desk", "Other"]);
}

#[test]
fn names_that_escape_the_folder_are_refused() {
    for name in ["", "  ", "../x", "a/b", ".hidden"] {
        assert!(profiles::check_name(name).is_err(), "{name:?}");
    }
    assert!(profiles::check_name("Gaming 2").is_ok());
}

#[test]
fn free_name_counts_up() {
    let paths = scratch("free-name");
    config::prepare(&paths).unwrap();
    assert_eq!(profiles::free_name(&paths.profiles, "Default"), "Default 2");
    assert_eq!(profiles::free_name(&paths.profiles, "New"), "New");
}

#[test]
fn invalid_curves_are_rejected() {
    let text = "[accel_x]\nmode = \"classic\"\nexponent_classic = 0.5\n";
    assert!(profiles::parse("Broken", text).is_err());
}

#[test]
fn mouse_settings_match_by_id_and_name() {
    let settings = Settings {
        mice: vec![MouseSettings { enabled: false, ..MouseSettings::for_mouse(&identity(1, 2, "Receiver Mouse")) }],
        ..Settings::default()
    };
    assert!(!settings.mouse(&identity(1, 2, "Receiver Mouse")).unwrap().enabled);
    assert!(settings.mouse(&identity(1, 2, "Receiver Keyboard")).is_none());
    let any = MouseSettings { name: String::new(), vendor: 1, product: 2, ..MouseSettings::default() };
    assert!(any.matches(&identity(1, 2, "Whatever")));
}

#[test]
fn settings_round_trip() {
    let mut settings = Settings { profile: "Gaming".into(), ..Settings::default() };
    settings.mouse_mut(&identity(0x046d, 0xc08b, "G Pro")).timing.dpi = 1600;
    assert_eq!(Settings::parse(&settings.to_toml()).unwrap(), settings);
}

#[test]
fn converts_settings_from_version_0_1() {
    let paths = scratch("legacy");
    fs::create_dir_all(&paths.directory).unwrap();
    fs::write(
        &paths.settings,
        r#"format = 1

[default_device]
disabled = false

[[profiles]]
name = "default"

[profiles.accel_x]
mode = "classic"
acceleration = 0.02

[[profiles]]
name = "slow/precise"
output_dpi = 500.0

[[devices]]
label = "G Pro"
profile = "slow/precise"

[devices.match]
vendor = 1133
product = 49291

[devices.config]
disabled = true
dpi = 1600
"#,
    )
    .unwrap();
    config::prepare(&paths).unwrap();
    assert_eq!(profiles::list(&paths.profiles).unwrap(), ["default", "slow-precise"]);
    let (settings, profile) = config::load_active(&paths).unwrap();
    assert_eq!(profile.name, "default");
    assert_eq!(profile.accel_x.mode, Mode::Classic);
    assert_eq!(profile.accel_x.acceleration, 0.02);
    assert_eq!(profiles::load(&paths.profiles, "slow-precise").unwrap().output_dpi, 500.0);
    let mouse = settings.mouse(&identity(1133, 49291, "anything")).unwrap();
    assert!(!mouse.enabled);
    assert_eq!(mouse.timing.dpi, 1600);
    assert!(paths.directory.join("settings-0.1.toml").exists());
    config::prepare(&paths).unwrap();
    assert_eq!(profiles::list(&paths.profiles).unwrap().len(), 2);
}
