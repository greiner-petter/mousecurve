//! Settings the math can not work with, as messages for the person.

use crate::accel::{AccelArgs, CapMode, DeviceTiming, LOOKUP_CAPACITY, Mode, Profile};

/// Collects the message of every check that fails.
fn failed<'a>(checks: impl IntoIterator<Item = (bool, &'a str)>) -> Vec<&'a str> {
    checks.into_iter().filter(|(failed, _)| *failed).map(|(_, message)| message).collect()
}

fn curve_problems(a: &AccelArgs) -> Vec<&'static str> {
    let points = &a.lookup_points;
    let needs_cap =
        a.mode == Mode::Jump || (matches!(a.mode, Mode::Classic | Mode::Power) && a.cap_mode == CapMode::InputOutput);
    failed([
        (a.mode == Mode::Lookup && points.len() < 2, "lookup mode needs at least 2 points"),
        (points.len() > LOOKUP_CAPACITY, "lookup table holds at most 257 points"),
        (
            points.first().is_some_and(|p| p[0] <= 0.0) || points.windows(2).any(|w| w[1][0] <= w[0][0]),
            "lookup points must have positive, increasing speeds",
        ),
        (a.input_offset < 0.0 || a.output_offset < 0.0, "offsets can not be negative"),
        (a.cap.x < 0.0, "cap input can not be negative"),
        (a.cap.x == 0.0 && needs_cap, "cap input can not be 0 here"),
        (a.cap.y < 0.0, "cap output can not be negative"),
        (a.cap.y == 0.0 && needs_cap, "cap output can not be 0 here"),
        (
            (a.mode == Mode::Classic && a.cap.x > 0.0 && a.cap.x < a.input_offset && a.cap_mode != CapMode::Output)
                || (a.mode == Mode::Power
                    && a.cap.y > 0.0
                    && a.cap.y < a.output_offset
                    && a.cap_mode != CapMode::Input),
            "cap is below the offset",
        ),
        (a.acceleration <= 0.0, "acceleration must be positive"),
        (a.scale <= 0.0, "scale must be positive"),
        (a.gamma <= 0.0, "gamma must be positive"),
        (a.decay_rate <= 0.0, "decay rate must be positive"),
        (a.motivity <= 1.0, "motivity must be greater than 1"),
        (a.exponent_classic <= 1.0, "classic exponent must be greater than 1"),
        (a.exponent_power <= 0.0, "power exponent must be positive"),
        (a.limit <= 0.0, "limit must be positive"),
        (a.sync_speed <= 0.0, "synchronous speed must be positive"),
        (a.midpoint <= 0.0, "midpoint must be positive"),
        (!(0.0..=1.0).contains(&a.smooth), "smooth must be between 0 and 1"),
    ])
}

fn curve_numbers(a: &AccelArgs) -> Vec<f64> {
    let numbers = [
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
    ];
    numbers.into_iter().chain(a.lookup_points.iter().flatten().copied()).collect()
}

/// Every problem with the profile, in one line.
pub fn validate_profile(p: &Profile) -> Result<(), String> {
    let s = &p.speed;
    let numbers = [
        ("domain weights", p.domain_weights.to_array().to_vec()),
        ("range weights", p.range_weights.to_array().to_vec()),
        ("horizontal curve", curve_numbers(&p.accel_x)),
        ("vertical curve", curve_numbers(&p.accel_y)),
        ("speed settings", vec![s.lp_norm, s.input_smooth_halflife, s.scale_smooth_halflife, s.output_smooth_halflife]),
        ("output DPI", vec![p.output_dpi]),
        ("ratios", vec![p.yx_ratio, p.lr_ratio, p.ud_ratio]),
        ("angles", vec![p.rotation_degrees, p.snap_degrees]),
        ("speed cap", vec![p.speed_min, p.speed_max]),
    ];
    if let Some((name, _)) = numbers.iter().find(|(_, values)| values.iter().any(|v| !v.is_finite())) {
        return Err(format!("{name} must be a finite number"));
    }
    let mut problems: Vec<String> = p
        .curve_axes()
        .iter()
        .flat_map(|&axis| curve_problems(p.args(axis)).into_iter().map(move |problem| format!("{axis}: {problem}")))
        .collect();
    problems.extend(
        failed([
            (p.speed_max < 0.0, "speed cap can not be negative"),
            (p.speed_max >= 0.0 && p.speed_max < p.speed_min, "maximum speed is less than minimum speed"),
            (!(0.0..=45.0).contains(&p.snap_degrees), "snap angle must be between 0 and 45 degrees"),
            (p.output_dpi == 0.0, "output DPI can not be 0"),
            (p.yx_ratio == 0.0, "Y/X ratio can not be 0"),
            (p.domain_weights.min_element() <= 0.0, "domain weights must be positive"),
            (p.lr_ratio <= 0.0 || p.ud_ratio <= 0.0, "left/right and up/down ratios must be positive"),
            (s.lp_norm <= 0.0, "Lp norm must be positive"),
            (p.range_weights.min_element() < 0.0, "range weights can not be negative"),
        ])
        .into_iter()
        .map(String::from),
    );
    if problems.is_empty() { Ok(()) } else { Err(problems.join("; ")) }
}

pub fn validate_timing(timing: &DeviceTiming) -> Result<(), String> {
    if !timing.time_min_ms.is_finite() || !timing.time_max_ms.is_finite() {
        return Err("time range must be a finite number".into());
    }
    let problems = failed([
        (timing.time_min_ms <= 0.0, "minimum time must be positive"),
        (timing.time_max_ms < timing.time_min_ms, "maximum time is less than minimum time"),
    ]);
    if problems.is_empty() { Ok(()) } else { Err(problems.join("; ")) }
}
