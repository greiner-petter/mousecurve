use crate::accel::{AccelArgs, CapMode, DeviceTiming, Mode, Profile};
use serde::Serialize;

fn failed<'a>(checks: impl IntoIterator<Item = (bool, &'a str)>) -> Vec<&'a str> {
    checks.into_iter().filter(|(failed, _)| *failed).map(|(_, message)| message).collect()
}

fn curve_problems(a: &AccelArgs) -> Vec<&'static str> {
    let points = &a.lookup_points;
    let needs_cap =
        a.mode == Mode::Jump || (matches!(a.mode, Mode::Classic | Mode::Power) && a.cap_mode == CapMode::InputOutput);
    failed([
        (a.mode == Mode::Lookup && points.len() < 2, "lookup mode needs at least 2 points"),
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

fn non_finite(value: &toml::Value, path: &str) -> Option<String> {
    match value {
        toml::Value::Float(number) if !number.is_finite() => Some(path.to_owned()),
        toml::Value::Table(table) => table.iter().find_map(|(key, value)| {
            non_finite(value, &if path.is_empty() { key.clone() } else { format!("{path}.{key}") })
        }),
        toml::Value::Array(items) => items.iter().find_map(|item| non_finite(item, path)),
        _ => None,
    }
}

fn check_finite(settings: &impl Serialize) -> Result<(), String> {
    let value = toml::Value::try_from(settings).map_err(|error| error.to_string())?;
    non_finite(&value, "").map_or(Ok(()), |path| Err(format!("{path} must be a finite number")))
}

pub fn validate_profile(p: &Profile) -> Result<(), String> {
    check_finite(p)?;
    let s = &p.speed;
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
            (p.sensitivity == 0.0, "sensitivity can not be 0"),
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
    check_finite(timing)?;
    let problems = failed([
        (timing.time_min_ms <= 0.0, "minimum time must be positive"),
        (timing.time_max_ms < timing.time_min_ms, "maximum time is less than minimum time"),
    ]);
    if problems.is_empty() { Ok(()) } else { Err(problems.join("; ")) }
}
