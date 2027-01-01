use mousecurve_core::accel::Profile;
use mousecurve_core::accel::{Axis, CapMode, Mode};
use mousecurve_core::config::{Config, MouseSettings};

struct Imported {
    names: Vec<String>,
    left_out: Vec<String>,
    curve: Profile,
    mice: Vec<MouseSettings>,
}

fn import(text: &str) -> anyhow::Result<Imported> {
    let mut config = Config::default();
    let summary = config.import(text)?;
    Ok(Imported {
        names: summary.profiles,
        left_out: summary.left_out,
        curve: config.profiles.current().clone(),
        mice: config.mice,
    })
}

const RAW_ACCEL_SETTINGS: &str = r#"{
  "version": "1.7.1",
  "defaultDeviceConfig": {
    "disable": false,
    "Use constant time interval based on polling rate": false,
    "DPI (normalizes input speed unit: counts/ms -> in/s)": 1600,
    "Polling rate Hz (keep at 0 for automatic adjustment)": 0
  },
  "profiles": [
    {
      "name": "default",
      "Stretches domain for horizontal vs vertical inputs": { "x": 1.0, "y": 1.0 },
      "Stretches accel range for horizontal vs vertical inputs": { "x": 1.0, "y": 1.0 },
      "Whole or horizontal accel parameters": {
        "mode": "classic",
        "Gain / Velocity": true,
        "inputOffset": 0.0,
        "outputOffset": 0.0,
        "acceleration": 0.02,
        "decayRate": 0.1,
        "gamma": 1.0,
        "motivity": 1.5,
        "exponentClassic": 2.0,
        "scale": 1.0,
        "exponentPower": 0.05,
        "limit": 1.5,
        "syncSpeed": 5.0,
        "smooth": 0.5,
        "Cap / Jump": { "x": 15.0, "y": 2.0 },
        "Cap mode": "output",
        "data": []
      },
      "Vertical accel parameters": {
        "mode": "lut",
        "Gain / Velocity": false,
        "inputOffset": 0.0, "outputOffset": 0.0, "acceleration": 0.005, "decayRate": 0.1, "gamma": 1.0,
        "motivity": 1.5, "exponentClassic": 2.0, "scale": 1.0, "exponentPower": 0.05, "limit": 1.5,
        "syncSpeed": 5.0, "smooth": 0.5,
        "Cap / Jump": { "x": 15.0, "y": 1.5 },
        "Cap mode": "in_out",
        "data": [1.1, 1.0, 10.0, 1.5]
      },
      "Input speed calculation parameters": {
        "Whole/combined accel (set false for 'by component' mode)": true,
        "lpNorm": 2.0,
        "Time in ms after which an input is weighted at half its original value.": 0.0,
        "Time in ms after which scale is weighted at half its original value.": 0.0,
        "Time in ms after which an output is weighted at half its original value.": 0.0
      },
      "Output DPI": 1200.0,
      "Y/X output DPI ratio (vertical sens multiplier)": 1.0,
      "L/R output DPI ratio (left sens multiplier)": 1.0,
      "U/D output DPI ratio (up sens multiplier)": 1.0,
      "Degrees of rotation": 2.0,
      "Degrees of angle snapping": 0.0,
      "Input Speed Cap": 0.0
    }
  ],
  "devices": [
    {
      "name": "G Pro Wireless",
      "profile": "default",
      "id": "HID\\VID_046D&PID_C539&MI_01&Col01",
      "config": {
        "disable": false,
        "DPI (normalizes input speed unit: counts/ms -> in/s)": 800,
        "Polling rate Hz (keep at 0 for automatic adjustment)": 1000
      }
    }
  ]
}"#;

#[test]
fn imports_raw_accel_settings() {
    let imported = import(RAW_ACCEL_SETTINGS).unwrap();
    let profile = &imported.curve;
    assert_eq!(imported.names, ["default"]);
    assert_eq!(imported.left_out, ["the default DPI of 1600"]);
    assert_eq!(profile.accel_x.mode, Mode::Classic);
    assert_eq!(profile.accel_x.acceleration, 0.02);
    assert_eq!(profile.accel_x.cap.y, 2.0);
    assert_eq!(profile.accel_y.mode, Mode::Lookup);
    assert_eq!(profile.accel_y.cap_mode, CapMode::InputOutput);
    assert_eq!(profile.accel_y.lookup_points, vec![[1.1, 1.0], [10.0, 1.5]]);
    assert_eq!(profile.linked_from, Some(Axis::X));
    assert_eq!(profile.sensitivity, 1.2);
    assert_eq!(profile.rotation_degrees, 2.0);
    let mouse = &imported.mice[0];
    assert_eq!((mouse.identity.vendor, mouse.identity.product), (0x046d, 0xc539));
    assert!(mouse.enabled);
    assert_eq!(mouse.dpi, 800);
    assert_eq!(mouse.polling_rate, 1000);
}

#[test]
fn rejects_invalid_json() {
    assert!(import("{ not json").is_err());
}

#[test]
fn every_profile_that_works_is_imported() {
    let text = RAW_ACCEL_SETTINGS.replacen(
        "\"profiles\": [",
        "\"profiles\": [{ \"name\": \"first\" }, { \"name\": \"broken\", \"Degrees of angle snapping\": 90.0 },",
        1,
    );
    let imported = import(&text).unwrap();
    assert_eq!(imported.names, ["first", "default"]);
    assert_eq!(imported.curve, Profile::default());
    assert_eq!(
        imported.left_out,
        [
            "the default DPI of 1600",
            "profile \"broken\": direction: angle_snapping must be between 0 and 45",
            "the choice of a profile for each mouse",
        ]
    );
}

#[test]
fn a_broken_first_profile_is_an_error() {
    let text =
        RAW_ACCEL_SETTINGS.replacen("\"Degrees of angle snapping\": 0.0", "\"Degrees of angle snapping\": 90.0", 1);
    assert!(import(&text).is_err());
}

#[test]
fn an_import_keeps_the_profiles_that_were_there() {
    let mut config = Config::default();
    config.profiles.rename("Default", "default").unwrap();
    config.profiles.current_mut().sensitivity = 3.0;
    let summary = config.import(RAW_ACCEL_SETTINGS).unwrap();
    assert_eq!(summary.profiles, ["default 2"]);
    assert_eq!((config.profiles.name(), config.profiles.current().sensitivity), ("default 2", 1.2));
    config.profiles.select("default").unwrap();
    assert_eq!(config.profiles.current().sensitivity, 3.0);
}

#[test]
fn an_import_never_replaces_the_settings_of_a_mouse() {
    let mut config = Config::default();
    config.import(RAW_ACCEL_SETTINGS).unwrap();
    let before = config.clone();
    assert_eq!(config.import(RAW_ACCEL_SETTINGS).unwrap().left_out.len(), 1);
    assert_eq!(config, before);

    config.mice[0].dpi += 1;
    let mice = config.mice.clone();
    let left_out = config.import(RAW_ACCEL_SETTINGS).unwrap().left_out;
    assert!(left_out[1].starts_with("the settings of "), "{left_out:?}");
    assert_eq!(config.mice, mice);
}
