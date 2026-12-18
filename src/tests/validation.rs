use crate::accel::validation::{CurveProblem, ValidationError};
use crate::accel::{AccelArgs, Axis, DeviceTiming, Mode, Profile, SpeedArgs, validate_profile, validate_timing};

#[test]
fn default_profile_is_valid() {
    assert_eq!(validate_profile(&Profile::default()), Ok(()));
}

#[test]
fn classic_exponent_must_exceed_one() {
    let profile = Profile {
        accel_x: AccelArgs { mode: Mode::Classic, exponent_classic: 1.0, ..AccelArgs::default() },
        ..Profile::default()
    };
    assert_eq!(
        validate_profile(&profile),
        Err(vec![ValidationError::Curve { axis: Axis::X, problem: CurveProblem::ExponentClassic }])
    );
}

#[test]
fn lookup_points_must_increase() {
    let profile = Profile {
        accel_x: AccelArgs { mode: Mode::Lookup, lookup_points: vec![[5.0, 1.0], [2.0, 1.5]], ..AccelArgs::default() },
        ..Profile::default()
    };
    assert_eq!(
        validate_profile(&profile),
        Err(vec![ValidationError::Curve { axis: Axis::X, problem: CurveProblem::LookupNotIncreasing }])
    );
}

#[test]
fn vertical_curve_is_checked_only_in_component_mode() {
    let broken = AccelArgs { smooth: 2.0, ..AccelArgs::default() };
    let whole = Profile { accel_y: broken.clone(), ..Profile::default() };
    assert_eq!(validate_profile(&whole), Ok(()));
    let component =
        Profile { accel_y: broken, speed: SpeedArgs { whole: false, ..SpeedArgs::default() }, ..Profile::default() };
    assert_eq!(
        validate_profile(&component),
        Err(vec![ValidationError::Curve { axis: Axis::Y, problem: CurveProblem::Smooth }])
    );
}

#[test]
fn non_finite_numbers_are_rejected() {
    let profile = Profile { output_dpi: f64::NAN, ..Profile::default() };
    assert_eq!(validate_profile(&profile), Err(vec![ValidationError::NotFinite("output DPI")]));
}

#[test]
fn timing_range_must_be_ordered() {
    let timing = DeviceTiming { time_min_ms: 5.0, time_max_ms: 1.0, ..DeviceTiming::default() };
    assert_eq!(validate_timing(&timing), Err(vec![ValidationError::TimeRangeInverted]));
}
