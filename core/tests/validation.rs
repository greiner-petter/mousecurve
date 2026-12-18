use mousecurve_core::accel::{AccelArgs, Mode, Profile, SpeedArgs, validate_profile};
use mousecurve_core::config::Config;

#[test]
fn default_profile_is_valid() {
    validate_profile(&Profile::default()).unwrap();
}

#[test]
fn classic_exponent_must_exceed_one() {
    let profile = Profile {
        accel_x: AccelArgs { mode: Mode::Classic, exponent_classic: 1.0, ..AccelArgs::default() },
        ..Profile::default()
    };
    assert_eq!(
        validate_profile(&profile).unwrap_err().to_string(),
        "horizontal curve: classic exponent must be greater than 1"
    );
}

#[test]
fn lookup_points_must_increase() {
    let profile = Profile {
        accel_x: AccelArgs { mode: Mode::Lookup, lookup_points: vec![[5.0, 1.0], [2.0, 1.5]], ..AccelArgs::default() },
        ..Profile::default()
    };
    assert_eq!(
        validate_profile(&profile).unwrap_err().to_string(),
        "horizontal curve: lookup points must have positive, increasing speeds"
    );
}

#[test]
fn vertical_curve_is_checked_only_in_component_mode() {
    let broken = AccelArgs { smooth: 2.0, ..AccelArgs::default() };
    let whole = Profile { accel_y: broken.clone(), ..Profile::default() };
    validate_profile(&whole).unwrap();
    let component =
        Profile { accel_y: broken, speed: SpeedArgs { whole: false, ..SpeedArgs::default() }, ..Profile::default() };
    assert_eq!(validate_profile(&component).unwrap_err().to_string(), "vertical curve: smooth must be between 0 and 1");
}

#[test]
fn non_finite_numbers_are_rejected() {
    let profile = Profile { sensitivity: f64::NAN, ..Profile::default() };
    assert_eq!(validate_profile(&profile).unwrap_err().to_string(), "sensitivity must be a finite number");
    let mut profile = Profile::default();
    profile.accel_x.cap.y = f64::INFINITY;
    assert_eq!(validate_profile(&profile).unwrap_err().to_string(), "accel_x.cap must be a finite number");
}

#[test]
fn timing_range_must_be_ordered() {
    let text = "[[mouse]]\nvendor = 1\nproduct = 2\ntime_min_ms = 5.0\ntime_max_ms = 1.0\n";
    let error = Config::parse(text).unwrap_err();
    assert_eq!(format!("{error:#}"), "mouse 0001:0002: maximum time is less than minimum time");
}
