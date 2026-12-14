use mousecurve_core::{CapMode, Mode};
use mousecurve_profile::{Settings, rawaccel};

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
        "data": [1.0, 1.0, 10.0, 1.5]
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
    let settings = rawaccel::import(RAW_ACCEL_SETTINGS).unwrap();
    let profile = &settings.profiles[0];
    assert_eq!(profile.accel_x.mode, Mode::Classic);
    assert_eq!(profile.accel_x.acceleration, 0.02);
    assert_eq!(profile.accel_x.cap.y, 2.0);
    assert_eq!(profile.accel_y.mode, Mode::Lookup);
    assert_eq!(profile.accel_y.cap_mode, CapMode::InputOutput);
    assert_eq!(profile.accel_y.lookup_points, vec![[1.0, 1.0], [10.0, 1.5]]);
    assert_eq!(profile.output_dpi, 1200.0);
    assert_eq!(profile.rotation_degrees, 2.0);
    assert_eq!(settings.default_device.timing.dpi, 1600);
    let rule = &settings.devices[0];
    assert_eq!((rule.matcher.vendor, rule.matcher.product), (0x046d, 0xc539));
    assert_eq!(rule.profile.as_deref(), Some("default"));
    assert_eq!(rule.config.timing.polling_rate, 1000);
}

#[test]
fn export_then_import_keeps_settings() {
    let settings = rawaccel::import(RAW_ACCEL_SETTINGS).unwrap();
    let again = rawaccel::import(&rawaccel::export(&settings)).unwrap();
    assert_eq!(again, settings);
}

#[test]
fn default_settings_survive_a_round_trip() {
    let settings = Settings::default();
    assert_eq!(rawaccel::import(&rawaccel::export(&settings)).unwrap(), settings);
}

#[test]
fn rejects_invalid_json() {
    assert!(rawaccel::import("{ not json").is_err());
}
