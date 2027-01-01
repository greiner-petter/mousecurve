use mousecurve_core::accel::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
use mousecurve_core::config::{BadFile, Config, MouseIdentity, MouseSettings};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const DEFAULT: &str = "profiles/Default.toml";

fn scratch() -> (TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("mousecurve");
    (directory, folder)
}

fn put(folder: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn load(files: &[(&str, &str)]) -> anyhow::Result<Config> {
    let (_directory, folder) = scratch();
    put(&folder, files);
    Config::load(&folder)
}

/// Without the path of the file, which is a temporary one here.
fn reason(files: &[(&str, &str)]) -> String {
    let error = load(files).unwrap_err();
    let BadFile(file) = error.downcast_ref().unwrap();
    let causes: Vec<String> = error.chain().skip(1).map(ToString::to_string).collect();
    format!("{}: {}", file.file_name().unwrap().display(), causes.join(": "))
}

fn text(config: &Config, path: &str) -> String {
    config.files().unwrap()[Path::new(path)].clone()
}

fn round_trip(config: &Config) -> Config {
    let (_directory, folder) = scratch();
    config.save(&folder, &Config::default()).unwrap();
    Config::load(&folder).unwrap()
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
fn missing_files_mean_the_defaults() {
    assert_eq!(load(&[]).unwrap(), Config::default());
    assert_eq!(load(&[("config.toml", ""), (DEFAULT, "")]).unwrap(), Config::default());
}

#[test]
fn missing_files_are_created_with_the_defaults() {
    let (_directory, folder) = scratch();
    Config::default().create_missing(&folder).unwrap();
    assert!(folder.join("config.toml").exists() && folder.join(DEFAULT).exists());
    assert_eq!(Config::load(&folder).unwrap(), Config::default());
}

#[test]
fn creating_missing_files_leaves_the_others_alone() {
    let (_directory, folder) = scratch();
    let files = [("config.toml", "profile = \"Gaming\"\n"), ("profiles/Gaming.toml", "sensitivity = 2.0\n")];
    put(&folder, &files);
    Config::load(&folder).unwrap().create_missing(&folder).unwrap();
    for (path, text) in files {
        assert_eq!(fs::read_to_string(folder.join(path)).unwrap(), text);
    }
    assert!(!folder.join(DEFAULT).exists());
}

#[test]
fn the_files_round_trip() {
    let mut config = with_curve(AccelArgs { mode: Mode::Natural, limit: 2.0, ..AccelArgs::default() });
    config.mouse_mut(&identity(0x046d, 0xc08b, "G Pro")).dpi = 1600;
    let gaming = config.profiles.add("Gaming", Profile { sensitivity: 2.0, ..Profile::default() });
    assert_eq!(round_trip(&config), config);
    config.profiles.select(&gaming).unwrap();
    assert_eq!(round_trip(&config), config);
}

#[test]
fn only_changed_settings_of_the_chosen_curve_are_written() {
    let config = with_curve(AccelArgs { mode: Mode::Classic, acceleration: 0.01, gamma: 3.0, ..AccelArgs::default() });
    assert_eq!(text(&config, "config.toml"), "version = 1\n");
    assert_eq!(text(&config, DEFAULT), "[curve]\ntype = \"classic\"\nacceleration = 0.01\n");
    assert_eq!(text(&Config::default(), DEFAULT), "");
}

#[test]
fn a_cap_keeps_only_the_values_it_uses() {
    let capped = |cap_mode| AccelArgs { mode: Mode::Power, cap: [20.0, 2.0].into(), cap_mode, ..AccelArgs::default() };
    let sensitivity = text(&with_curve(capped(CapMode::Output)), DEFAULT);
    assert!(sensitivity.contains("cap_sensitivity = 2.0") && !sensitivity.contains("cap_speed"));
    let speed = text(&with_curve(capped(CapMode::Input)), DEFAULT);
    assert!(speed.contains("cap = \"speed\"\ncap_speed = 20.0") && !speed.contains("cap_sensitivity"));
}

#[test]
fn separate_curves_are_horizontal_and_vertical() {
    let config = with_profile(Profile {
        speed: SpeedArgs { whole: false, ..SpeedArgs::default() },
        accel_x: AccelArgs { mode: Mode::Jump, ..AccelArgs::default() },
        ..Profile::default()
    });
    let text = text(&config, DEFAULT);
    assert!(text.contains("[horizontal]\ntype = \"jump\"\n"));
    assert!(text.contains("[vertical]\ntype = \"off\"\n"));
    assert_eq!(round_trip(&config), config);
    assert!(load(&[(DEFAULT, "[curve]\ntype = \"off\"\n[vertical]\ntype = \"off\"\n")]).is_err());
}

#[test]
fn linking_uses_one_curve_and_keeps_the_other() {
    let curve = |mode| AccelArgs { mode, ..AccelArgs::default() };
    let separate = Profile {
        speed: SpeedArgs { whole: false, ..SpeedArgs::default() },
        accel_x: curve(Mode::Jump),
        accel_y: curve(Mode::NoAccel),
        ..Profile::default()
    };
    for (from, table, mode) in [(Axis::X, "horizontal", Mode::Jump), (Axis::Y, "vertical", Mode::NoAccel)] {
        let mut profile = separate.clone();
        profile.link(from);
        assert_eq!(profile.curve_axes(), [Axis::X]);
        assert_eq!(profile.accel_x.mode, mode);

        let config = with_profile(profile);
        assert!(text(&config, DEFAULT).starts_with(&format!("linked = \"{table}\"\n")));
        let mut loaded = round_trip(&config);
        assert_eq!(loaded, config);
        loaded.profiles.current_mut().unlink();
        assert_eq!(loaded.profiles.current(), &separate);
    }
    for curves in ["", "[curve]\ntype = \"off\"\n"] {
        assert!(load(&[(DEFAULT, &format!("linked = \"vertical\"\n{curves}"))]).is_err());
    }
}

#[test]
fn curves_start_out_the_same_when_they_are_first_separated() {
    let curve = AccelArgs { mode: Mode::Jump, ..AccelArgs::default() };
    let mut profile = Profile { accel_x: curve.clone(), ..Profile::default() };
    profile.unlink();
    assert_eq!((&profile.accel_x, &profile.accel_y), (&curve, &curve));
}

#[test]
fn unknown_settings_are_errors() {
    for file in [
        (DEFAULT, "sensitivty = 2.0\n"),
        (DEFAULT, "[curve]\ntype = \"classic\"\ngamma = 2.0\n"),
        (DEFAULT, "[curve]\ntype = \"off\"\nlimit = 2.0\n"),
        ("config.toml", "[[mouse]]\nid = \"046d:c08b\"\ndpii = 1600\n"),
        ("config.toml", "[profiles.Default]\nsensitivity = 1.0\n"),
    ] {
        assert!(load(&[file]).is_err(), "{file:?}");
    }
}

#[test]
fn problems_name_their_file_and_setting() {
    assert_eq!(
        reason(&[(DEFAULT, "[curve]\ntype = \"classic\"\npower = 0.5\n")]),
        "Default.toml: curve: power must be greater than 1"
    );
    assert_eq!(
        reason(&[("config.toml", "profile = \"Other\"\n"), ("profiles/Other.toml", "sensitivity = inf\n")]),
        "Other.toml: sensitivity must be a finite number"
    );
    assert_eq!(
        reason(&[("config.toml", "profile = \"B\"\n"), ("profiles/A.toml", "")]),
        "config.toml: profile = \"B\", but there is no such profile"
    );
}

#[test]
fn a_file_that_is_no_text_is_named() {
    let (_directory, folder) = scratch();
    put(&folder, &[(DEFAULT, "")]);
    fs::write(folder.join(DEFAULT), [0xff, 0xfe]).unwrap();
    let error = Config::load(&folder).unwrap_err();
    assert_eq!(error.downcast_ref::<BadFile>().unwrap().0, folder.join(DEFAULT));
}

#[test]
fn a_broken_profile_matters_only_in_use() {
    let (_directory, folder) = scratch();
    put(&folder, &[("profiles/Broken.toml", "sensitivity = inf\n")]);
    let before = Config::load(&folder).unwrap();
    let broken: Vec<_> = before.profiles.broken().collect();
    assert_eq!(broken, [("Broken", "sensitivity must be a finite number")]);

    let mut config = before.clone();
    assert!(config.profiles.select("Broken").is_err());
    assert!(config.profiles.rename("Default", "Broken").is_err());
    assert_eq!(config.profiles.add("Broken", Profile::default()), "Broken 2");
    config.save(&folder, &before).unwrap();
    assert_eq!(fs::read_to_string(folder.join("profiles/Broken.toml")).unwrap(), "sensitivity = inf\n");
}

#[test]
fn newer_files_are_refused() {
    assert!(load(&[("config.toml", "version = 2\n")]).is_err());
}

#[test]
fn a_profile_dropped_into_the_folder_waits_to_be_chosen() {
    let files = [("profiles/B.toml", "sensitivity = 2.0\n"), ("profiles/.C.toml", "?"), ("profiles/D.toml.bak", "?")];
    let mut config = load(&files).unwrap();
    assert_eq!(config.profiles, {
        let mut expected = Config::default().profiles;
        expected.add("B", Profile { sensitivity: 2.0, ..Profile::default() });
        expected
    });
    config.profiles.select("B").unwrap();
    assert_eq!(text(&config, "config.toml"), "version = 1\nprofile = \"B\"\n");
}

#[test]
fn a_save_touches_only_what_changed() {
    let (_directory, folder) = scratch();
    put(&folder, &[("config.toml", "# mine\n"), ("profiles/A.toml", "# mine\n"), ("profiles/B.toml", "")]);
    let before = Config::load(&folder).unwrap();
    put(&folder, &[("profiles/New.toml", "sensitivity = 3.0\n")]);

    let mut config = before.clone();
    config.profiles.rename("B", "C").unwrap();
    config.profiles.current_mut().sensitivity = 2.0;
    config.save(&folder, &before).unwrap();
    for (path, text) in [
        ("config.toml", "# mine\n"),
        ("profiles/A.toml", "# mine\n"),
        ("profiles/C.toml", ""),
        ("profiles/New.toml", "sensitivity = 3.0\n"),
        (DEFAULT, "sensitivity = 2.0\n"),
    ] {
        assert_eq!(fs::read_to_string(folder.join(path)).unwrap(), text, "{path}");
    }
    assert!(!folder.join("profiles/B.toml").exists());
}

#[test]
fn a_profile_that_does_not_work_is_not_saved() {
    let (_directory, folder) = scratch();
    let mut config = Config::default();
    config.profiles.add("B", Profile { sensitivity: f64::NAN, ..Profile::default() });
    assert!(config.save(&folder, &Config::default()).is_err());
    assert!(!folder.exists());
}

#[test]
fn every_profile_name_is_a_file_name() {
    let mut config = Config::default();
    for (wanted, name) in [("../a/b", "-a-b"), (".hidden", "hidden"), ("", "Profile"), ("v1.2", "v1.2")] {
        assert_eq!(config.profiles.add(wanted, Profile::default()), name);
    }
    assert!(config.profiles.rename("v1.2", "a/b").is_err());
    assert_eq!(round_trip(&config), config);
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
    let text = text(&config, "config.toml");
    assert!(text.ends_with("[[mouse]]\nid = \"046d:c08b\"\nname = \"G Pro\"\ndpi = 1600\n"), "{text}");
    assert!(!text.contains("Viper"));
    assert!(load(&[("config.toml", "[[mouse]]\nid = \"46d:c08b\"\n")]).is_err());
}

#[test]
fn acceleration_is_on_unless_the_file_says_off() {
    assert!(Config::default().active);
    let off = load(&[("config.toml", "active = false\n")]).unwrap();
    assert!(!off.active);
    assert_eq!(round_trip(&off), off);
}

#[test]
fn an_unknown_file_is_not_imported() {
    let mut config = Config::default();
    for text in ["", "hello", "sensitivity = 1.2\n[curve]\ntype = \"classic\"", "{}"] {
        assert!(config.import(text).is_err());
    }
    assert_eq!(config, Config::default());
}
