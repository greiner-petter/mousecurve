use mousecurve_core::accel::{AccelArgs, CapMode, Mode, Profile, SpeedArgs};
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

fn with_profile(profile: Profile) -> Config {
    let mut config = Config::default();
    *config.profiles.current_mut() = profile;
    config
}

fn with_curve(args: AccelArgs) -> Config {
    with_profile(Profile { accel_x: args, ..Profile::default() })
}

#[test]
fn a_missing_file_means_the_defaults() {
    let (_directory, path) = scratch();
    assert_eq!(Config::load(&path).unwrap(), Config::default());
}

#[test]
fn the_file_round_trips() {
    let (_directory, path) = scratch();
    let mut config = with_curve(AccelArgs { mode: Mode::Natural, limit: 2.0, ..AccelArgs::default() });
    config.mouse_mut(&identity(0x046d, 0xc08b, "G Pro")).dpi = 1600;
    config.save(&path).unwrap();
    assert_eq!(Config::load(&path).unwrap(), config);
}

#[test]
fn only_changed_settings_of_the_chosen_curve_are_written() {
    let config = with_curve(AccelArgs { mode: Mode::Classic, acceleration: 0.01, gamma: 3.0, ..AccelArgs::default() });
    assert_eq!(
        config.text().unwrap(),
        "version = 1\n\n[profiles.Default.curve]\ntype = \"classic\"\nacceleration = 0.01\n"
    );
}

#[test]
fn defaults_write_almost_nothing() {
    assert_eq!(Config::default().text().unwrap(), "version = 1\n\n[profiles.Default]\n");
    assert_eq!(Config::parse("").unwrap(), Config::default());
}

#[test]
fn a_cap_keeps_only_the_values_it_uses() {
    let capped = |cap_mode| AccelArgs { mode: Mode::Power, cap: [20.0, 2.0].into(), cap_mode, ..AccelArgs::default() };
    let sensitivity = with_curve(capped(CapMode::Output)).text().unwrap();
    assert!(sensitivity.contains("cap_sensitivity = 2.0") && !sensitivity.contains("cap_speed"));
    let speed = with_curve(capped(CapMode::Input)).text().unwrap();
    assert!(speed.contains("cap = \"speed\"\ncap_speed = 20.0") && !speed.contains("cap_sensitivity"));
}

#[test]
fn separate_curves_are_horizontal_and_vertical() {
    let config = with_profile(Profile {
        speed: SpeedArgs { whole: false, ..SpeedArgs::default() },
        accel_x: AccelArgs { mode: Mode::Jump, ..AccelArgs::default() },
        ..Profile::default()
    });
    let text = config.text().unwrap();
    assert!(text.contains("[profiles.Default.horizontal]\ntype = \"jump\"\n"));
    assert!(text.contains("[profiles.Default.vertical]\ntype = \"off\"\n"));
    assert_eq!(Config::parse(&text).unwrap(), config);
    assert!(
        Config::parse("[profiles.Default.curve]\ntype = \"off\"\n[profiles.Default.vertical]\ntype = \"off\"\n")
            .is_err()
    );
}

#[test]
fn unknown_settings_are_errors() {
    for text in [
        "[profiles.Default]\nsensitivty = 2.0\n",
        "[profiles.Default.curve]\ntype = \"classic\"\ngamma = 2.0\n",
        "[profiles.Default.curve]\ntype = \"off\"\nlimit = 2.0\n",
        "[[mouse]]\nid = \"046d:c08b\"\ndpii = 1600\n",
        "[curve]\nsensitivity = 1.0\n",
    ] {
        assert!(Config::parse(text).is_err(), "{text}");
    }
}

#[test]
fn invalid_values_name_their_setting() {
    let error = Config::parse("[profiles.Default.curve]\ntype = \"classic\"\npower = 0.5\n").unwrap_err();
    assert_eq!(format!("{error:#}"), "profiles.Default: curve: power must be greater than 1");
    let error = Config::parse("[profiles.Default]\nsensitivity = inf\n").unwrap_err();
    assert_eq!(format!("{error:#}"), "profiles.Default: sensitivity must be a finite number");
}

#[test]
fn newer_files_are_refused() {
    assert!(Config::parse("version = 2\n").is_err());
}

#[test]
fn one_of_several_profiles_is_in_use() {
    let text = "version = 1\nprofile = \"B\"\n\n[profiles.A]\n\n[profiles.B]\nsensitivity = 2.0\n";
    let config = Config::parse(text).unwrap();
    assert_eq!((config.profiles.name(), config.profiles.current().sensitivity), ("B", 2.0));
    assert_eq!(config.text().unwrap(), text);
}

#[test]
fn the_profile_in_use_is_never_a_guess() {
    assert_eq!(Config::parse("[profiles.Gaming]\n").unwrap().profiles.name(), "Gaming");
    assert!(Config::parse("[profiles.A]\n[profiles.B]\n").is_err());
    assert!(Config::parse("profile = \"B\"\n[profiles.A]\n").is_err());
    assert!(Config::parse("profile = \"B\"\n").is_err());
}

#[test]
fn profiles_that_are_not_in_use_are_checked_too() {
    let (_directory, path) = scratch();
    let error = Config::parse("profile = \"A\"\n[profiles.A]\n[profiles.B]\nsensitivity = inf\n").unwrap_err();
    assert_eq!(format!("{error:#}"), "profiles.B: sensitivity must be a finite number");
    let mut config = Config::default();
    config.profiles.add("B", Profile { sensitivity: f64::NAN, ..Profile::default() });
    assert!(config.save(&path).is_err());
    assert!(!path.exists());
}

#[test]
fn profiles_can_be_added_selected_renamed_and_removed() {
    let mut profiles = Config::default().profiles;
    let fast = Profile { sensitivity: 2.0, ..Profile::default() };
    assert_eq!(profiles.add("Default", fast.clone()), "Default 2");
    assert_eq!(profiles.add("Default", fast.clone()), "Default 3");
    assert_eq!(profiles.name(), "Default");

    profiles.select("Default 2").unwrap();
    assert_eq!(profiles.current(), &fast);
    assert!(profiles.select("Missing").is_err());

    profiles.rename("Default 2", "Fast").unwrap();
    assert_eq!((profiles.name(), profiles.current()), ("Fast", &fast));
    profiles.rename("Fast", "Fast").unwrap();
    assert!(profiles.rename("Fast", "Default").is_err());
    assert!(profiles.rename("Missing", "New").is_err());

    assert!(profiles.remove("Fast").is_err());
    assert!(profiles.remove("Missing").is_err());
    profiles.remove("Default").unwrap();
    assert_eq!(profiles.iter().map(|(name, _)| name).collect::<Vec<_>>(), ["Default 3", "Fast"]);
}

#[test]
fn mouse_settings_match_by_id() {
    let config = Config {
        mice: vec![MouseSettings {
            identity: identity(1, 2, "Receiver Mouse"),
            enabled: false,
            ..MouseSettings::default()
        }],
        ..Config::default()
    };
    assert!(!config.mouse(&identity(1, 2, "Receiver Mouse")).unwrap().enabled);
    assert!(!config.mouse(&identity(1, 2, "Another Name")).unwrap().enabled);
    assert!(config.mouse(&identity(1, 3, "Receiver Mouse")).is_none());
}

#[test]
fn mice_are_written_by_id_and_only_when_changed() {
    let mut config = Config::default();
    config.mouse_mut(&identity(0x046d, 0xc08b, "G Pro")).dpi = 1600;
    config.mouse_mut(&identity(0x1532, 0x008a, "Viper"));
    let text = config.text().unwrap();
    assert!(text.ends_with("[[mouse]]\nid = \"046d:c08b\"\nname = \"G Pro\"\ndpi = 1600\n"), "{text}");
    assert!(!text.contains("Viper"));
    assert!(Config::parse("[[mouse]]\nid = \"46d:c08b\"\n").is_err());
}

#[test]
fn acceleration_is_on_unless_the_file_says_off() {
    assert!(Config::default().active);
    let off = Config::parse("active = false\n").unwrap();
    assert!(!off.active);
    assert_eq!(Config::parse(&off.text().unwrap()).unwrap(), off);
}

#[test]
fn an_unknown_file_is_not_imported() {
    let mut config = Config::default();
    for text in ["", "hello", "sensitivity = 1.2\n[curve]\ntype = \"classic\"", "{}"] {
        assert!(config.import(text).is_err());
    }
    assert_eq!(config, Config::default());
}
