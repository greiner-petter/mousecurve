use super::file::ProfileFile;
use crate::accel::{AccelArgs, CapMode, Curve, Mode, Profile};
use crate::engine::table_positions;
use anyhow::bail;
use toml::Value;

type Check = (bool, &'static str);

fn failed(checks: Vec<Check>) -> impl Iterator<Item = &'static str> {
    checks.into_iter().filter(|(failed, _)| *failed).map(|(_, message)| message)
}

fn cap_checks(a: &AccelArgs) -> Vec<Check> {
    let (speed, sensitivity) = (a.cap_mode != CapMode::Output, a.cap_mode != CapMode::Input);
    let both = speed && sensitivity;
    vec![
        (speed && a.cap.x < 0.0, "cap_speed can not be negative"),
        (both && a.cap.x == 0.0, "cap_speed must be positive here"),
        (sensitivity && a.cap.y < 0.0, "cap_sensitivity can not be negative"),
        (both && a.cap.y == 0.0, "cap_sensitivity must be positive here"),
        (
            a.mode == Mode::Classic && speed && a.cap.x > 0.0 && a.cap.x < a.input_offset,
            "cap_speed is below speed_offset",
        ),
        (
            a.mode == Mode::Power && sensitivity && a.cap.y > 0.0 && a.cap.y < a.output_offset,
            "cap_sensitivity is below sensitivity_offset",
        ),
    ]
}

fn curve_checks(a: &AccelArgs) -> Vec<Check> {
    let speed_offset = (a.input_offset < 0.0, "speed_offset can not be negative");
    let smoothness = (a.smooth < 0.0, "smoothness can not be negative");
    let motivity = (a.motivity <= 0.0 || a.motivity == 1.0, "motivity must be positive and not 1");
    match a.mode {
        Mode::NoAccel => Vec::new(),
        Mode::Classic => [
            cap_checks(a),
            vec![
                speed_offset,
                (a.acceleration <= 0.0, "acceleration must be positive"),
                (a.exponent_classic <= 1.0, "power must be greater than 1"),
            ],
        ]
        .concat(),
        Mode::Power => [
            cap_checks(a),
            vec![
                (a.output_offset < 0.0, "sensitivity_offset can not be negative"),
                (a.scale <= 0.0, "scale must be positive"),
                (a.exponent_power <= 0.0, "exponent must be positive"),
            ],
        ]
        .concat(),
        Mode::Natural => vec![speed_offset, (a.decay_rate <= 0.0, "decay_rate must be positive")],
        Mode::Synchronous => vec![
            smoothness,
            motivity,
            (a.gamma == 0.0, "gamma can not be 0"),
            (a.sync_speed <= 0.0, "sync_speed must be positive"),
        ],
        Mode::Motivity => vec![motivity, (a.midpoint <= 0.0, "midpoint must be positive")],
        Mode::Jump => vec![smoothness, (a.cap.x <= 0.0, "jump_speed must be positive")],
        Mode::Lookup => vec![
            (a.lookup_points.is_empty(), "a lookup curve needs a point"),
            (
                a.lookup_points.first().is_some_and(|p| p[0] <= 0.0)
                    || a.lookup_points.windows(2).any(|w| w[1][0] <= w[0][0]),
                "lookup points need positive speeds, each above the one before",
            ),
        ],
    }
}

fn curve_problems(args: &AccelArgs) -> Vec<String> {
    let problems: Vec<String> = failed(curve_checks(args)).map(String::from).collect();
    if !problems.is_empty() {
        return problems;
    }
    let curve = Curve::new(args);
    let undefined = table_positions().find(|&speed| !curve.sensitivity(speed).is_finite());
    undefined.map(|speed| format!("these settings give no sensitivity at speed {speed}")).into_iter().collect()
}

fn non_finite(value: &Value, path: &str) -> Option<String> {
    match value {
        Value::Float(number) if !number.is_finite() => Some(path.to_owned()),
        Value::Table(table) => table.iter().find_map(|(key, value)| {
            non_finite(value, &if path.is_empty() { key.clone() } else { format!("{path}.{key}") })
        }),
        Value::Array(items) => items.iter().find_map(|item| non_finite(item, path)),
        _ => None,
    }
}

pub fn validate_profile(p: &Profile) -> anyhow::Result<()> {
    if let Some(path) = non_finite(&Value::try_from(ProfileFile::read(p))?, "") {
        bail!("{path} must be a finite number");
    }
    let mut problems: Vec<String> = p
        .curve_axes()
        .iter()
        .flat_map(|&axis| {
            let table = match p.linked_from {
                _ if !p.speed.whole => axis.table(),
                Some(from) => from.table(),
                None => "curve",
            };
            curve_problems(p.args(axis)).into_iter().map(move |problem| format!("{table}: {problem}"))
        })
        .collect();
    problems.extend(
        failed(vec![
            (p.speed_max < 0.0, "speed_limits: maximum can not be negative"),
            (p.speed_max > 0.0 && p.speed_max < p.speed_min, "speed_limits: maximum is below minimum"),
            (!(0.0..=45.0).contains(&p.snap_degrees), "direction: angle_snapping must be between 0 and 45"),
            (
                p.domain_weights.min_element() < 0.0,
                "anisotropy: horizontal_speed and vertical_speed can not be negative",
            ),
            (p.speed.lp_norm <= 0.0, "anisotropy: distance_norm must be positive"),
        ])
        .map(String::from),
    );
    if problems.is_empty() { Ok(()) } else { bail!(problems.join("; ")) }
}
