use crate::accel::{AccelArgs, CapMode, DeviceTiming, Mode, Profile};
use anyhow::bail;
use serde::Serialize;

fn failed<'a>(checks: impl IntoIterator<Item = (bool, &'a str)>) -> Vec<&'a str> {
    checks.into_iter().filter(|(failed, _)| *failed).map(|(_, message)| message).collect()
}

fn curve_problems(a: &AccelArgs) -> Vec<&'static str> {
    let points = &a.lookup_points;
    let jump = a.mode == Mode::Jump;
    let capped = matches!(a.mode, Mode::Classic | Mode::Power);
    let needs_cap = jump || (capped && a.cap_mode == CapMode::InputOutput);
    let (speed, sensitivity) = if jump {
        ("jump_speed must be positive", "jump_sensitivity must be positive")
    } else {
        ("cap_speed must be positive here", "cap_sensitivity must be positive here")
    };
    failed([
        (a.mode == Mode::Lookup && points.len() < 2, "a lookup curve needs at least 2 points"),
        (
            points.first().is_some_and(|p| p[0] <= 0.0) || points.windows(2).any(|w| w[1][0] <= w[0][0]),
            "lookup points need positive speeds, each above the one before",
        ),
        (a.input_offset < 0.0, "speed_offset can not be negative"),
        (a.output_offset < 0.0, "sensitivity_offset can not be negative"),
        (a.cap.x < 0.0, if jump { speed } else { "cap_speed can not be negative" }),
        (a.cap.x == 0.0 && needs_cap, speed),
        (a.cap.y < 0.0, if jump { sensitivity } else { "cap_sensitivity can not be negative" }),
        (a.cap.y == 0.0 && needs_cap, sensitivity),
        (
            a.mode == Mode::Classic && a.cap.x > 0.0 && a.cap.x < a.input_offset && a.cap_mode != CapMode::Output,
            "cap_speed is below speed_offset",
        ),
        (
            a.mode == Mode::Power && a.cap.y > 0.0 && a.cap.y < a.output_offset && a.cap_mode != CapMode::Input,
            "cap_sensitivity is below sensitivity_offset",
        ),
        (a.acceleration <= 0.0, "acceleration must be positive"),
        (a.scale <= 0.0, "scale must be positive"),
        (a.gamma <= 0.0, "gamma must be positive"),
        (a.decay_rate <= 0.0, "decay_rate must be positive"),
        (a.motivity <= 1.0, "motivity must be greater than 1"),
        (a.exponent_classic <= 1.0, "power must be greater than 1"),
        (a.exponent_power <= 0.0, "exponent must be positive"),
        (a.limit <= 0.0, "limit must be positive"),
        (a.sync_speed <= 0.0, "sync_speed must be positive"),
        (a.midpoint <= 0.0, "midpoint must be positive"),
        (!(0.0..=1.0).contains(&a.smooth), "smoothness must be between 0 and 1"),
    ])
}

pub fn non_finite(value: &toml::Value, path: &str) -> Option<String> {
    match value {
        toml::Value::Float(number) if !number.is_finite() => Some(path.to_owned()),
        toml::Value::Table(table) => table.iter().find_map(|(key, value)| {
            non_finite(value, &if path.is_empty() { key.clone() } else { format!("{path}.{key}") })
        }),
        toml::Value::Array(items) => items.iter().find_map(|item| non_finite(item, path)),
        _ => None,
    }
}

fn check_finite(settings: &impl Serialize) -> anyhow::Result<()> {
    match non_finite(&toml::Value::try_from(settings)?, "") {
        Some(path) => bail!("{path} must be a finite number"),
        None => Ok(()),
    }
}

pub fn validate_profile(p: &Profile) -> anyhow::Result<()> {
    check_finite(p)?;
    let s = &p.speed;
    let mut problems: Vec<String> = p
        .curve_axes()
        .iter()
        .flat_map(|&axis| {
            let table = if s.whole { "curve" } else { axis.table() };
            curve_problems(p.args(axis)).into_iter().map(move |problem| format!("{table}: {problem}"))
        })
        .collect();
    problems.extend(
        failed([
            (p.speed_max < 0.0, "speed_limits: maximum can not be negative"),
            (p.speed_max >= 0.0 && p.speed_max < p.speed_min, "speed_limits: maximum is below minimum"),
            (!(0.0..=45.0).contains(&p.snap_degrees), "direction: angle_snapping must be between 0 and 45"),
            (p.sensitivity == 0.0, "sensitivity can not be 0"),
            (p.yx_ratio == 0.0, "direction: vertical can not be 0"),
            (p.lr_ratio <= 0.0, "direction: left_vs_right must be positive"),
            (p.ud_ratio <= 0.0, "direction: up_vs_down must be positive"),
            (p.domain_weights.min_element() <= 0.0, "anisotropy: horizontal_speed and vertical_speed must be positive"),
            (s.lp_norm <= 0.0, "anisotropy: distance_norm must be positive"),
            (
                p.range_weights.min_element() < 0.0,
                "anisotropy: horizontal_acceleration and vertical_acceleration can not be negative",
            ),
        ])
        .into_iter()
        .map(String::from),
    );
    if problems.is_empty() { Ok(()) } else { bail!(problems.join("; ")) }
}

pub fn validate_timing(timing: &DeviceTiming) -> anyhow::Result<()> {
    check_finite(timing)?;
    let problems = failed([
        (timing.time_min_ms <= 0.0, "min_time_ms must be positive"),
        (timing.time_max_ms < timing.time_min_ms, "max_time_ms is below min_time_ms"),
    ]);
    if problems.is_empty() { Ok(()) } else { bail!(problems.join("; ")) }
}
