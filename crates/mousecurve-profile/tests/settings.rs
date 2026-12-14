use mousecurve_core::{AccelArgs, Mode, Profile};
use mousecurve_profile::{DeviceConfig, DeviceIdentity, DeviceMatch, DeviceRule, Settings, SettingsError};

fn identity(vendor: u16, product: u16, name: &str) -> DeviceIdentity {
    DeviceIdentity { vendor, product, name: name.into() }
}

fn two_profiles() -> Settings {
    let fast = Profile {
        name: "fast".into(),
        accel_x: AccelArgs { mode: Mode::Natural, ..AccelArgs::default() },
        ..Profile::default()
    };
    Settings {
        profiles: vec![Profile::default(), fast],
        devices: vec![DeviceRule {
            label: "G Pro".into(),
            matcher: DeviceMatch { vendor: 0x046d, product: 0xc08b, name: None },
            profile: Some("fast".into()),
            config: DeviceConfig { disabled: false, timing: Default::default() },
        }],
        ..Settings::default()
    }
}

#[test]
fn toml_round_trips() {
    let settings = two_profiles();
    let document = settings.to_toml();
    assert_eq!(Settings::parse(&document).unwrap(), settings);
}

#[test]
fn empty_document_gives_defaults() {
    assert_eq!(Settings::parse("").unwrap(), Settings::default());
}

#[test]
fn matching_device_gets_its_profile() {
    let settings = two_profiles();
    let resolved = settings.resolve(&identity(0x046d, 0xc08b, "Logitech G Pro")).unwrap();
    assert_eq!(resolved.profile.name, "fast");
}

#[test]
fn other_devices_get_the_first_profile() {
    let settings = two_profiles();
    let resolved = settings.resolve(&identity(0x1532, 0x0084, "Razer")).unwrap();
    assert_eq!(resolved.profile.name, "default");
    assert_eq!(resolved.config, &settings.default_device);
}

#[test]
fn name_narrows_a_match() {
    let matcher = DeviceMatch { vendor: 1, product: 2, name: Some("Receiver Mouse".into()) };
    assert!(matcher.matches(&identity(1, 2, "Receiver Mouse")));
    assert!(!matcher.matches(&identity(1, 2, "Receiver Keyboard")));
}

#[test]
fn rules_must_name_existing_profiles() {
    let mut settings = two_profiles();
    settings.devices[0].profile = Some("missing".into());
    assert!(matches!(settings.validate(), Err(SettingsError::UnknownProfile { .. })));
}

#[test]
fn profile_names_must_be_unique() {
    let mut settings = two_profiles();
    settings.profiles[1].name = "default".into();
    assert!(matches!(settings.validate(), Err(SettingsError::DuplicateProfile(_))));
}

#[test]
fn invalid_curves_are_rejected_on_parse() {
    let document = "[[profiles]]\nname = \"broken\"\n[profiles.accel_x]\nmode = \"classic\"\nexponent_classic = 0.5\n";
    assert!(matches!(Settings::parse(document), Err(SettingsError::InvalidProfile { .. })));
}

#[test]
fn newer_formats_are_rejected() {
    assert!(matches!(Settings::parse("format = 99"), Err(SettingsError::UnsupportedFormat(99))));
}

#[test]
fn settings_round_trip_through_a_file() {
    let directory = std::env::temp_dir().join(format!("mousecurve-file-{}", std::process::id()));
    let path = directory.join("settings.toml");
    assert_eq!(Settings::load(&path).expect("missing file loads defaults"), Settings::default());
    let mut settings = Settings::default();
    settings.profiles[0].output_dpi = 1600.0;
    settings.save(&path).expect("saves");
    assert_eq!(Settings::load(&path).expect("loads"), settings);
    std::fs::write(&path, "profiles = 3").expect("writes");
    assert!(Settings::load(&path).is_err());
    std::fs::remove_dir_all(directory).ok();
}
