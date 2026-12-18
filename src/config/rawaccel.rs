//! Imports the settings.json of Raw Accel, the Windows tool whose curves
//! mousecurve reproduces. Missing fields keep mousecurve's defaults.

use super::MouseSettings;
use crate::accel::{AccelArgs, CapMode, DeviceTiming, Mode, Profile, SpeedArgs, Vec2};
use anyhow::{Context, bail};
use serde_json::Value;

/// Reads the number at `key`, or keeps `default`.
fn number(value: &Value, key: &str, default: f64) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn flag(value: &Value, key: &str, default: bool) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn vector(value: &Value, key: &str, default: Vec2) -> Vec2 {
    let Some(value) = value.get(key) else { return default };
    Vec2::new(number(value, "x", default.x), number(value, "y", default.y))
}

/// Reads the text at `key` as one of `choices`.
fn choice<T: Copy>(value: &Value, key: &str, default: T, choices: &[(&str, T)]) -> anyhow::Result<T> {
    let Some(name) = value.get(key).and_then(Value::as_str) else { return Ok(default) };
    match choices.iter().find(|(choice, _)| *choice == name) {
        Some(&(_, chosen)) => Ok(chosen),
        None => bail!("unknown {key} \"{name}\""),
    }
}

fn curve(raw: &Value) -> anyhow::Result<AccelArgs> {
    let d = AccelArgs::default();
    let modes = [
        ("classic", Mode::Classic),
        ("jump", Mode::Jump),
        ("natural", Mode::Natural),
        ("synchronous", Mode::Synchronous),
        ("power", Mode::Power),
        ("lut", Mode::Lookup),
        ("noaccel", Mode::NoAccel),
    ];
    let mode = choice(raw, "mode", d.mode, &modes)?;
    let cap_modes = [("in_out", CapMode::InputOutput), ("input", CapMode::Input), ("output", CapMode::Output)];
    // Raw Accel keeps the table as single precision pairs.
    let data: Vec<f64> = raw
        .get("data")
        .and_then(Value::as_array)
        .map(|data| data.iter().filter_map(Value::as_f64).map(|v| f64::from(v as f32)).collect())
        .unwrap_or_default();
    let lookup_points = if mode == Mode::Lookup { data.as_chunks::<2>().0.to_vec() } else { Vec::new() };
    Ok(AccelArgs {
        mode,
        gain: flag(raw, "Gain / Velocity", d.gain),
        input_offset: number(raw, "inputOffset", d.input_offset),
        output_offset: number(raw, "outputOffset", d.output_offset),
        acceleration: number(raw, "acceleration", d.acceleration),
        decay_rate: number(raw, "decayRate", d.decay_rate),
        gamma: number(raw, "gamma", d.gamma),
        motivity: number(raw, "motivity", d.motivity),
        exponent_classic: number(raw, "exponentClassic", d.exponent_classic),
        scale: number(raw, "scale", d.scale),
        exponent_power: number(raw, "exponentPower", d.exponent_power),
        limit: number(raw, "limit", d.limit),
        sync_speed: number(raw, "syncSpeed", d.sync_speed),
        smooth: number(raw, "smooth", d.smooth),
        cap: vector(raw, "Cap / Jump", d.cap),
        cap_mode: choice(raw, "Cap mode", d.cap_mode, &cap_modes)?,
        lookup_points,
        ..d
    })
}

fn profile(raw: &Value) -> anyhow::Result<Profile> {
    let d = Profile::default();
    let none = Value::Null;
    let speed = raw.get("Input speed calculation parameters").unwrap_or(&none);
    let curve_at = |key| curve(raw.get(key).unwrap_or(&none));
    Ok(Profile {
        domain_weights: vector(raw, "Stretches domain for horizontal vs vertical inputs", d.domain_weights),
        range_weights: vector(raw, "Stretches accel range for horizontal vs vertical inputs", d.range_weights),
        accel_x: curve_at("Whole or horizontal accel parameters")?,
        accel_y: curve_at("Vertical accel parameters")?,
        speed: SpeedArgs {
            whole: flag(speed, "Whole/combined accel (set false for 'by component' mode)", d.speed.whole),
            lp_norm: number(speed, "lpNorm", d.speed.lp_norm),
            input_smooth_halflife: number(
                speed,
                "Time in ms after which an input is weighted at half its original value.",
                d.speed.input_smooth_halflife,
            ),
            scale_smooth_halflife: number(
                speed,
                "Time in ms after which scale is weighted at half its original value.",
                d.speed.scale_smooth_halflife,
            ),
            output_smooth_halflife: number(
                speed,
                "Time in ms after which an output is weighted at half its original value.",
                d.speed.output_smooth_halflife,
            ),
        },
        output_dpi: number(raw, "Output DPI", d.output_dpi),
        yx_ratio: number(raw, "Y/X output DPI ratio (vertical sens multiplier)", d.yx_ratio),
        lr_ratio: number(raw, "L/R output DPI ratio (left sens multiplier)", d.lr_ratio),
        ud_ratio: number(raw, "U/D output DPI ratio (up sens multiplier)", d.ud_ratio),
        rotation_degrees: number(raw, "Degrees of rotation", d.rotation_degrees),
        snap_degrees: number(raw, "Degrees of angle snapping", d.snap_degrees),
        speed_min: 0.0,
        speed_max: number(raw, "Input Speed Cap", d.speed_max),
    })
}

/// A device id like `HID\VID_046D&PID_C539&MI_01` as vendor and product.
fn vendor_and_product(id: &str) -> Option<(u16, u16)> {
    let id = id.to_ascii_uppercase();
    let hex_after = |key: &str| {
        let start = id.find(key)? + key.len();
        let digits: String = id[start..].chars().take_while(char::is_ascii_hexdigit).collect();
        u16::from_str_radix(&digits, 16).ok()
    };
    Some((hex_after("VID_")?, hex_after("PID_")?))
}

fn mouse(raw: &Value) -> Option<MouseSettings> {
    let (vendor, product) = vendor_and_product(raw.get("id")?.as_str()?)?;
    let none = Value::Null;
    let config = raw.get("config").unwrap_or(&none);
    let d = DeviceTiming::default();
    let whole = |key, default: u32| {
        config.get(key).and_then(Value::as_i64).map_or(default, |v| u32::try_from(v.max(0)).unwrap_or(u32::MAX))
    };
    let timing = DeviceTiming {
        dpi: whole("DPI (normalizes input speed unit: counts/ms -> in/s)", d.dpi),
        polling_rate: whole("Polling rate Hz (keep at 0 for automatic adjustment)", d.polling_rate),
        lock_to_polling_rate: flag(config, "Use constant time interval based on polling rate", d.lock_to_polling_rate),
        time_min_ms: number(config, "minimumTime", d.time_min_ms),
        time_max_ms: number(config, "maximumTime", d.time_max_ms),
    };
    Some(MouseSettings { name: String::new(), vendor, product, enabled: !flag(config, "disable", false), timing })
}

/// What a Raw Accel settings file holds, in mousecurve's terms.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    /// Each curve with its name.
    pub profiles: Vec<(String, Profile)>,
    pub mice: Vec<MouseSettings>,
}

pub fn import(json: &str) -> anyhow::Result<Imported> {
    let raw: Value = serde_json::from_str(json).context("this is not a Raw Accel settings file")?;
    let list = |key| raw.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let mut profiles = Vec::new();
    for raw in list("profiles") {
        let name = raw.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        let profile = profile(raw).with_context(|| format!("profile \"{name}\""))?;
        super::check_curve(&profile).with_context(|| format!("profile \"{name}\""))?;
        profiles.push((name, profile));
    }
    Ok(Imported { profiles, mice: list("devices").iter().filter_map(mouse).collect() })
}
