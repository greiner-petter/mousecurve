use mousecurve_core::accel::{AccelArgs, CapMode, Mode, Profile, SpeedArgs, Vec2};
use mousecurve_core::config::validate_profile;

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
    assert_eq!(validate_profile(&profile).unwrap_err().to_string(), "curve: power must be greater than 1");
}

#[test]
fn lookup_points_must_increase() {
    let profile = Profile {
        accel_x: AccelArgs { mode: Mode::Lookup, lookup_points: vec![[5.0, 1.0], [2.0, 1.5]], ..AccelArgs::default() },
        ..Profile::default()
    };
    assert_eq!(
        validate_profile(&profile).unwrap_err().to_string(),
        "curve: lookup points need positive speeds, each above the one before"
    );
}

#[test]
fn vertical_curve_is_checked_only_in_component_mode() {
    let broken = AccelArgs { mode: Mode::Jump, smooth: -1.0, ..AccelArgs::default() };
    let whole = Profile { accel_y: broken.clone(), ..Profile::default() };
    validate_profile(&whole).unwrap();
    let component =
        Profile { accel_y: broken, speed: SpeedArgs { whole: false, ..SpeedArgs::default() }, ..Profile::default() };
    assert_eq!(validate_profile(&component).unwrap_err().to_string(), "vertical: smoothness can not be negative");
}

#[test]
fn non_finite_numbers_are_rejected() {
    let profile = Profile { sensitivity: f64::NAN, ..Profile::default() };
    assert_eq!(validate_profile(&profile).unwrap_err().to_string(), "sensitivity must be a finite number");
    let mut profile = Profile::default();
    profile.accel_x.mode = Mode::Classic;
    profile.accel_x.cap.y = f64::INFINITY;
    assert_eq!(validate_profile(&profile).unwrap_err().to_string(), "curve.cap_sensitivity must be a finite number");
}

fn with_curve(args: AccelArgs) -> Profile {
    Profile { accel_x: args, ..Profile::default() }
}

#[test]
fn unusual_values_with_working_math_are_accepted() {
    let curve = |mode| AccelArgs { mode, ..AccelArgs::default() };
    let curves = [
        AccelArgs { limit: 0.0, ..curve(Mode::Natural) },
        AccelArgs { limit: -1.0, ..curve(Mode::Natural) },
        AccelArgs { cap: Vec2::new(10.0, 0.0), ..curve(Mode::Jump) },
        AccelArgs { cap: Vec2::new(10.0, -1.0), smooth: 3.0, ..curve(Mode::Jump) },
        AccelArgs { gamma: -1.0, ..curve(Mode::Synchronous) },
        AccelArgs { motivity: 0.5, smooth: 3.0, ..curve(Mode::Synchronous) },
        AccelArgs { motivity: 0.5, ..curve(Mode::Motivity) },
        AccelArgs { lookup_points: vec![[5.0, 1.3]], ..curve(Mode::Lookup) },
    ];
    let base = Profile::default;
    let profiles = [
        Profile { sensitivity: 0.0, ..base() },
        Profile { yx_ratio: 0.0, lr_ratio: 0.0, ud_ratio: -1.0, ..base() },
        Profile { range_weights: Vec2::new(-1.0, 0.0), domain_weights: Vec2::ZERO, ..base() },
        Profile { speed_min: 3.0, ..base() },
    ];
    for profile in curves.into_iter().map(with_curve).chain(profiles) {
        validate_profile(&profile).unwrap_or_else(|error| panic!("{error}: {profile:?}"));
    }
}

#[test]
fn settings_the_curve_does_not_use_are_ignored() {
    let leftovers = AccelArgs {
        mode: Mode::Classic,
        cap: Vec2::new(-1.0, 1.5),
        cap_mode: CapMode::Output,
        limit: f64::NAN,
        lookup_points: vec![[5.0, 1.0], [2.0, 1.0]],
        ..AccelArgs::default()
    };
    validate_profile(&with_curve(leftovers)).unwrap();
}

#[test]
fn curves_without_a_number_are_refused() {
    for args in [
        AccelArgs { mode: Mode::Classic, exponent_classic: 1e300, cap: Vec2::ZERO, ..AccelArgs::default() },
        AccelArgs { mode: Mode::Motivity, growth_rate: 1e9, gain: false, ..AccelArgs::default() },
        AccelArgs { mode: Mode::Synchronous, motivity: 1.0, ..AccelArgs::default() },
    ] {
        assert!(validate_profile(&with_curve(args.clone())).is_err(), "{args:?}");
    }
}
