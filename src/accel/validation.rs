use crate::accel::{AccelArgs, Axis, CapMode, DeviceTiming, LOOKUP_CAPACITY, Mode, Profile};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ValidationError {
    #[error("{axis}: {problem}")]
    Curve { axis: Axis, problem: CurveProblem },
    #[error("profile name can not be empty")]
    EmptyName,
    #[error("{0} must be a finite number")]
    NotFinite(&'static str),
    #[error("speed cap can not be negative")]
    NegativeSpeedCap,
    #[error("maximum speed is less than minimum speed")]
    SpeedRangeInverted,
    #[error("snap angle must be between 0 and 45 degrees")]
    SnapOutOfRange,
    #[error("output DPI can not be 0")]
    ZeroOutputDpi,
    #[error("Y/X ratio can not be 0")]
    ZeroYxRatio,
    #[error("domain weights must be positive")]
    DomainWeightsNotPositive,
    #[error("left/right and up/down ratios must be positive")]
    DirectionalRatioNotPositive,
    #[error("Lp norm must be positive")]
    LpNormNotPositive,
    #[error("range weights can not be negative")]
    RangeWeightsNegative,
    #[error("minimum time must be positive")]
    TimeMinNotPositive,
    #[error("maximum time is less than minimum time")]
    TimeRangeInverted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CurveProblem {
    #[error("lookup mode needs at least 2 points")]
    TooFewLookupPoints,
    #[error("lookup table holds at most 257 points")]
    TooManyLookupPoints,
    #[error("lookup points must have positive, increasing speeds")]
    LookupNotIncreasing,
    #[error("offsets can not be negative")]
    NegativeOffset,
    #[error("cap input can not be negative")]
    NegativeCapInput,
    #[error("cap input can not be 0 here")]
    ZeroCapInput,
    #[error("cap output can not be negative")]
    NegativeCapOutput,
    #[error("cap output can not be 0 here")]
    ZeroCapOutput,
    #[error("cap is below the offset")]
    CapBelowOffset,
    #[error("acceleration must be positive")]
    Acceleration,
    #[error("scale must be positive")]
    Scale,
    #[error("gamma must be positive")]
    Gamma,
    #[error("decay rate must be positive")]
    DecayRate,
    #[error("motivity must be greater than 1")]
    Motivity,
    #[error("classic exponent must be greater than 1")]
    ExponentClassic,
    #[error("power exponent must be positive")]
    ExponentPower,
    #[error("limit must be positive")]
    Limit,
    #[error("synchronous speed must be positive")]
    SyncSpeed,
    #[error("midpoint must be positive")]
    Midpoint,
    #[error("smooth must be between 0 and 1")]
    Smooth,
}

fn curve_problems(args: &AccelArgs) -> Vec<CurveProblem> {
    let mut problems = Vec::new();
    let mut check = |failed: bool, problem| {
        if failed {
            problems.push(problem);
        }
    };
    let points = &args.lookup_points;
    if args.mode == Mode::Lookup {
        check(points.len() < 2, CurveProblem::TooFewLookupPoints);
    }
    check(points.len() > LOOKUP_CAPACITY, CurveProblem::TooManyLookupPoints);
    check(
        points.first().is_some_and(|p| p[0] <= 0.0) || points.windows(2).any(|w| w[1][0] <= w[0][0]),
        CurveProblem::LookupNotIncreasing,
    );
    check(args.input_offset < 0.0 || args.output_offset < 0.0, CurveProblem::NegativeOffset);
    let needs_cap = args.mode == Mode::Jump
        || (matches!(args.mode, Mode::Classic | Mode::Power) && args.cap_mode == CapMode::InputOutput);
    check(args.cap.x < 0.0, CurveProblem::NegativeCapInput);
    check(args.cap.x == 0.0 && needs_cap, CurveProblem::ZeroCapInput);
    check(args.cap.y < 0.0, CurveProblem::NegativeCapOutput);
    check(args.cap.y == 0.0 && needs_cap, CurveProblem::ZeroCapOutput);
    check(
        (args.mode == Mode::Classic
            && args.cap.x > 0.0
            && args.cap.x < args.input_offset
            && args.cap_mode != CapMode::Output)
            || (args.mode == Mode::Power
                && args.cap.y > 0.0
                && args.cap.y < args.output_offset
                && args.cap_mode != CapMode::Input),
        CurveProblem::CapBelowOffset,
    );
    check(args.acceleration <= 0.0, CurveProblem::Acceleration);
    check(args.scale <= 0.0, CurveProblem::Scale);
    check(args.gamma <= 0.0, CurveProblem::Gamma);
    check(args.decay_rate <= 0.0, CurveProblem::DecayRate);
    check(args.motivity <= 1.0, CurveProblem::Motivity);
    check(args.exponent_classic <= 1.0, CurveProblem::ExponentClassic);
    check(args.exponent_power <= 0.0, CurveProblem::ExponentPower);
    check(args.limit <= 0.0, CurveProblem::Limit);
    check(args.sync_speed <= 0.0, CurveProblem::SyncSpeed);
    check(args.midpoint <= 0.0, CurveProblem::Midpoint);
    check(!(0.0..=1.0).contains(&args.smooth), CurveProblem::Smooth);
    problems
}

fn finite_numbers(profile: &Profile) -> impl Iterator<Item = (&'static str, f64)> + '_ {
    let curve = |a: &AccelArgs| {
        [
            a.input_offset,
            a.output_offset,
            a.acceleration,
            a.decay_rate,
            a.gamma,
            a.motivity,
            a.exponent_classic,
            a.scale,
            a.exponent_power,
            a.limit,
            a.sync_speed,
            a.growth_rate,
            a.midpoint,
            a.smooth,
            a.cap.x,
            a.cap.y,
        ]
        .into_iter()
        .chain(a.lookup_points.iter().flatten().copied())
        .collect::<Vec<_>>()
    };
    let p = profile;
    [
        ("domain weights", vec![p.domain_weights.x, p.domain_weights.y]),
        ("range weights", vec![p.range_weights.x, p.range_weights.y]),
        ("horizontal curve", curve(&p.accel_x)),
        ("vertical curve", curve(&p.accel_y)),
        (
            "speed settings",
            vec![
                p.speed.lp_norm,
                p.speed.input_smooth_halflife,
                p.speed.scale_smooth_halflife,
                p.speed.output_smooth_halflife,
            ],
        ),
        ("output DPI", vec![p.output_dpi]),
        ("ratios", vec![p.yx_ratio, p.lr_ratio, p.ud_ratio]),
        ("angles", vec![p.rotation_degrees, p.snap_degrees]),
        ("speed cap", vec![p.speed_min, p.speed_max]),
    ]
    .into_iter()
    .flat_map(|(name, values)| values.into_iter().map(move |v| (name, v)))
}

pub fn validate_profile(profile: &Profile) -> Result<(), Vec<ValidationError>> {
    let mut errors = Vec::new();
    if let Some((name, _)) = finite_numbers(profile).find(|(_, v)| !v.is_finite()) {
        return Err(vec![ValidationError::NotFinite(name)]);
    }
    for &axis in profile.curve_axes() {
        errors.extend(
            curve_problems(profile.args(axis)).into_iter().map(|problem| ValidationError::Curve { axis, problem }),
        );
    }
    let mut check = |failed: bool, error| {
        if failed {
            errors.push(error);
        }
    };
    check(profile.name.trim().is_empty(), ValidationError::EmptyName);
    check(profile.speed_max < 0.0, ValidationError::NegativeSpeedCap);
    check(profile.speed_max >= 0.0 && profile.speed_max < profile.speed_min, ValidationError::SpeedRangeInverted);
    check(!(0.0..=45.0).contains(&profile.snap_degrees), ValidationError::SnapOutOfRange);
    check(profile.output_dpi == 0.0, ValidationError::ZeroOutputDpi);
    check(profile.yx_ratio == 0.0, ValidationError::ZeroYxRatio);
    check(
        profile.domain_weights.x <= 0.0 || profile.domain_weights.y <= 0.0,
        ValidationError::DomainWeightsNotPositive,
    );
    check(profile.lr_ratio <= 0.0 || profile.ud_ratio <= 0.0, ValidationError::DirectionalRatioNotPositive);
    check(profile.speed.lp_norm <= 0.0, ValidationError::LpNormNotPositive);
    check(profile.range_weights.x < 0.0 || profile.range_weights.y < 0.0, ValidationError::RangeWeightsNegative);
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

pub fn validate_timing(timing: &DeviceTiming) -> Result<(), Vec<ValidationError>> {
    let mut errors = Vec::new();
    if !timing.time_min_ms.is_finite() || !timing.time_max_ms.is_finite() {
        return Err(vec![ValidationError::NotFinite("time range")]);
    }
    if timing.time_min_ms <= 0.0 {
        errors.push(ValidationError::TimeMinNotPositive);
    }
    if timing.time_max_ms < timing.time_min_ms {
        errors.push(ValidationError::TimeRangeInverted);
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
