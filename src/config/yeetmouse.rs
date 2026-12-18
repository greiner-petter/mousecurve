use super::Imported;
use crate::accel::{AccelArgs, Axis, CapMode, Mode, Profile, Vec2, sample_curve, validate_profile};
use anyhow::{Context, bail};
use std::collections::HashMap;
use std::f64::consts::TAU;

const ALIASES: [(&str, &str); 8] = [
    ("sensitivity", "sens"),
    ("ratio_yx", "ratioyx"),
    ("output_cap", "outcap"),
    ("input_cap", "incap"),
    ("acceleration", "accel"),
    ("acceleration_mode", "accelmode"),
    ("use_smoothing", "usesmoothing"),
    ("rotation_angle", "rotation"),
];
const KNOWN: [&str; 15] = [
    "sens",
    "ratioyx",
    "outcap",
    "incap",
    "offset",
    "accel",
    "exponent",
    "midpoint",
    "motivity",
    "prescale",
    "accelmode",
    "usesmoothing",
    "rotation",
    "lut_size",
    "lut_data",
];
const SAMPLES: usize = 256;
const SAMPLE_START: f64 = -6.0;
const SAMPLE_STOP: f64 = 9.0;
// The speed YeetMouse uses at and below zero.
const LOWEST_SPEED: f64 = 0.01;

#[derive(Clone, Copy, PartialEq, Eq)]
enum YeetMode {
    Current,
    Linear,
    Power,
    Classic,
    Motivity,
    Synchronous,
    Natural,
    Jump,
    Lookup,
}

const MODES: [(&str, YeetMode); 10] = [
    ("AccelMode_Current", YeetMode::Current),
    ("AccelMode_Linear", YeetMode::Linear),
    ("AccelMode_Power", YeetMode::Power),
    ("AccelMode_Classic", YeetMode::Classic),
    ("AccelMode_Motivity", YeetMode::Motivity),
    ("AccelMode_Synchronous", YeetMode::Synchronous),
    ("AccelMode_Natural", YeetMode::Natural),
    ("AccelMode_Jump", YeetMode::Jump),
    ("AccelMode_Lut", YeetMode::Lookup),
    ("AccelMode_CustomCurve", YeetMode::Lookup),
];

struct Settings(HashMap<String, String>);

impl Settings {
    fn parse(text: &str) -> Self {
        let entries = text.lines().filter_map(|line| line.split_once('=')).map(|(key, value)| {
            let key = key.trim().to_ascii_lowercase();
            let key = ALIASES.iter().find(|(alias, _)| *alias == key).map_or(key, |(_, name)| (*name).to_owned());
            (key, value.trim().to_owned())
        });
        Settings(entries.collect())
    }

    fn number(&self, key: &str, default: f64) -> anyhow::Result<f64> {
        match self.0.get(key) {
            None => Ok(default),
            Some(value) => value.parse().with_context(|| format!("{key} is not a number")),
        }
    }

    fn mode(&self) -> anyhow::Result<YeetMode> {
        let Some(value) = self.0.get("accelmode") else { return Ok(YeetMode::Linear) };
        // Numbers above 4 skip Synchronous and Natural, which came later.
        let by_number = value.parse::<usize>().ok().map(|n| if n > 4 { n + 2 } else { n });
        let found = match by_number {
            Some(index) => MODES.get(index),
            None => MODES.iter().find(|(name, _)| name == value),
        };
        found.map(|&(_, mode)| mode).with_context(|| format!("unknown accelMode \"{value}\""))
    }

    fn lookup_points(&self) -> anyhow::Result<Vec<[f64; 2]>> {
        let data = self.0.get("lut_data").map_or("", String::as_str);
        let values = data
            .split([',', ';'])
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.parse::<f64>().with_context(|| format!("LUT_data has \"{value}\"")))
            .collect::<anyhow::Result<Vec<f64>>>()?;
        let size = self.number("lut_size", (values.len() / 2) as f64)? as usize;
        Ok(values.as_chunks::<2>().0.iter().take(size).copied().collect())
    }
}

enum Shape {
    Curve(AccelArgs),
    Formula(Box<dyn Fn(f64) -> f64>),
}

fn shape(settings: &Settings) -> anyhow::Result<Shape> {
    let number = |key, default| settings.number(key, default);
    let (a, e, m, k) =
        (number("accel", 0.1)?, number("exponent", 1.8)?, number("midpoint", 1.3)?, number("motivity", 1.5)?);
    let gain = number("usesmoothing", 1.0)? != 0.0;
    let cap = |cap: f64| Vec2::new(0.0, if gain { cap } else { 0.0 });
    let base = AccelArgs { gain, cap_mode: CapMode::Output, cap: Vec2::ZERO, ..AccelArgs::default() };
    let args = match settings.mode()? {
        YeetMode::Current => AccelArgs { mode: Mode::NoAccel, ..base },
        YeetMode::Linear => {
            AccelArgs { mode: Mode::Classic, acceleration: a, exponent_classic: 2.0, cap: cap(m), ..base }
        }
        YeetMode::Classic => {
            AccelArgs { mode: Mode::Classic, acceleration: a, exponent_classic: e, cap: cap(m), ..base }
        }
        YeetMode::Power => {
            AccelArgs { mode: Mode::Power, scale: a, exponent_power: e, output_offset: m, cap: cap(k), ..base }
        }
        // A logistic curve over speed, which Jump covers while its smoothing stays within 1.
        YeetMode::Motivity if m >= TAU => {
            AccelArgs { mode: Mode::Jump, gain: false, cap: Vec2::new(m, a), smooth: TAU / m, ..base }
        }
        YeetMode::Motivity => return Ok(Shape::Formula(Box::new(move |x| 1.0 + (a - 1.0) / (1.0 + (m - x).exp())))),
        YeetMode::Synchronous => {
            AccelArgs { mode: Mode::Synchronous, sync_speed: a, gamma: e, smooth: m, motivity: k, ..base }
        }
        YeetMode::Natural => AccelArgs { mode: Mode::Natural, input_offset: m, limit: e, decay_rate: a, ..base },
        YeetMode::Jump => AccelArgs { mode: Mode::Jump, cap: Vec2::new(m, a), smooth: e, ..base },
        YeetMode::Lookup => {
            AccelArgs { mode: Mode::Lookup, gain: false, lookup_points: settings.lookup_points()?, ..base }
        }
    };
    Ok(Shape::Curve(args))
}

impl Shape {
    fn at(&self, x: f64) -> f64 {
        match self {
            Shape::Curve(args) => {
                let profile = Profile { accel_x: args.clone(), ..Profile::default() };
                sample_curve(&profile, Axis::X, [x])[0].sensitivity
            }
            Shape::Formula(formula) => formula(x),
        }
    }
}

fn crossing(f: impl Fn(f64) -> f64, limit: f64, (mut low, mut high): (f64, f64)) -> f64 {
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if (f(middle) < limit) == (f(low) < limit) { low = middle } else { high = middle }
    }
    (low + high) / 2.0
}

pub fn import(text: &str) -> anyhow::Result<Imported> {
    let settings = Settings::parse(text);
    if !settings.0.keys().any(|key| KNOWN.contains(&key.as_str())) {
        bail!("this is not a Raw Accel or YeetMouse settings file");
    }
    let number = |key, default| settings.number(key, default);
    let (sensitivity, pre_scale) = (number("sens", 1.0)?, number("prescale", 1.0)?);
    let (input_cap, offset, output_cap) = (number("incap", 0.0)?, number("offset", 0.0)?, number("outcap", 0.0)?);
    let shape = shape(&settings)?;
    let accel_x = match shape {
        Shape::Curve(args) if offset == 0.0 && input_cap <= 0.0 && output_cap <= 0.0 && pre_scale == 1.0 => args,
        shape => {
            let uncapped = |x: f64| {
                let x = if input_cap > 0.0 { (x * pre_scale).min(input_cap) } else { x * pre_scale };
                shape.at(if x - offset > 0.0 { x - offset } else { LOWEST_SPEED })
            };
            let limit = if output_cap > 0.0 { output_cap / sensitivity } else { f64::INFINITY };
            let grid = (0..SAMPLES)
                .map(|i| (SAMPLE_START + (SAMPLE_STOP - SAMPLE_START) * i as f64 / (SAMPLES - 1) as f64).exp2());
            let corners = [offset / pre_scale, input_cap / pre_scale];
            let mut speeds: Vec<f64> = grid.chain(corners).filter(|x| x.is_finite() && *x > 0.0).collect();
            speeds.sort_by(f64::total_cmp);
            speeds.dedup();
            let caps: Vec<f64> = speeds
                .windows(2)
                .filter(|pair| (uncapped(pair[0]) < limit) != (uncapped(pair[1]) < limit))
                .map(|pair| crossing(uncapped, limit, (pair[0], pair[1])))
                .collect();
            speeds.extend(caps);
            speeds.sort_by(f64::total_cmp);
            let lookup_points = speeds.iter().map(|&x| [x, uncapped(x).min(limit)]).collect();
            AccelArgs { mode: Mode::Lookup, gain: false, lookup_points, ..AccelArgs::default() }
        }
    };
    let curve = Profile {
        accel_x,
        sensitivity: sensitivity * pre_scale,
        yx_ratio: number("ratioyx", 1.0)?,
        rotation_degrees: number("rotation", 0.0)?,
        ..Profile::default()
    };
    validate_profile(&curve).context("YeetMouse")?;
    Ok(Imported { name: "YeetMouse".to_owned(), curve, mice: Vec::new() })
}
