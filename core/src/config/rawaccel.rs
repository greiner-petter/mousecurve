use super::{Imported, MouseIdentity, MouseSettings, Source, validate_profile};
use crate::accel::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs, Vec2};
use anyhow::{Context, bail};
use serde_json::Value;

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
    let data: Vec<f64> = raw
        .get("data")
        .and_then(Value::as_array)
        .map(|data| data.iter().filter_map(Value::as_f64).collect())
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

fn convert(raw: &Value) -> anyhow::Result<Profile> {
    let d = Profile::default();
    let none = Value::Null;
    let speed = raw.get("Input speed calculation parameters").unwrap_or(&none);
    let curve_at = |key| curve(raw.get(key).unwrap_or(&none));
    let whole = flag(speed, "Whole/combined accel (set false for 'by component' mode)", d.speed.whole);
    let accel_y = curve_at("Vertical accel parameters")?;
    Ok(Profile {
        domain_weights: vector(raw, "Stretches domain for horizontal vs vertical inputs", d.domain_weights),
        range_weights: vector(raw, "Stretches accel range for horizontal vs vertical inputs", d.range_weights),
        accel_x: curve_at("Whole or horizontal accel parameters")?,
        linked_from: (whole && accel_y.mode != Mode::NoAccel).then_some(Axis::X),
        accel_y,
        speed: SpeedArgs {
            whole,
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
        sensitivity: number(raw, "Output DPI", d.sensitivity * 1000.0) / 1000.0,
        yx_ratio: number(raw, "Y/X output DPI ratio (vertical sens multiplier)", d.yx_ratio),
        lr_ratio: number(raw, "L/R output DPI ratio (left sens multiplier)", d.lr_ratio),
        ud_ratio: number(raw, "U/D output DPI ratio (up sens multiplier)", d.ud_ratio),
        rotation_degrees: number(raw, "Degrees of rotation", d.rotation_degrees),
        snap_degrees: number(raw, "Degrees of angle snapping", d.snap_degrees),
        speed_max: number(raw, "Input Speed Cap", d.speed_max),
        ..d
    })
}

/// From a device id like `HID\VID_046D&PID_C539&MI_01`.
fn vendor_and_product(id: &str) -> Option<(u16, u16)> {
    let id = id.to_ascii_uppercase();
    let hex_after = |key: &str| {
        let start = id.find(key)? + key.len();
        let digits: String = id[start..].chars().take_while(char::is_ascii_hexdigit).collect();
        u16::from_str_radix(&digits, 16).ok()
    };
    Some((hex_after("VID_")?, hex_after("PID_")?))
}

fn device_config(config: &Value, identity: MouseIdentity) -> MouseSettings {
    let whole = |key| config.get(key).and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).unwrap_or_default();
    MouseSettings {
        identity,
        enabled: !flag(config, "disable", false),
        dpi: whole("DPI (normalizes input speed unit: counts/ms -> in/s)"),
        polling_rate: whole("Polling rate Hz (keep at 0 for automatic adjustment)"),
    }
}

fn mouse(raw: &Value) -> Option<MouseSettings> {
    let (vendor, product) = vendor_and_product(raw.get("id")?.as_str()?)?;
    let identity = MouseIdentity { vendor, product, ..MouseIdentity::default() };
    Some(device_config(raw.get("config").unwrap_or(&Value::Null), identity))
}

fn name(profile: &Value) -> &str {
    profile.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()).unwrap_or(Source::RawAccel.name())
}

fn profile(raw: &Value) -> anyhow::Result<Profile> {
    let context = || format!("profile \"{}\"", name(raw));
    let profile = convert(raw).with_context(context)?;
    validate_profile(&profile).with_context(context)?;
    Ok(profile)
}

fn left_out_defaults(raw: &Value) -> Vec<String> {
    let defaults = device_config(raw.get("defaultDeviceConfig").unwrap_or(&Value::Null), MouseIdentity::default());
    [
        (defaults.dpi > 0, format!("the default DPI of {}", defaults.dpi)),
        (defaults.polling_rate > 0, format!("the default polling rate of {} Hz", defaults.polling_rate)),
        (!defaults.enabled, "switching mice off by default".to_owned()),
    ]
    .into_iter()
    .filter_map(|(present, setting)| present.then_some(setting))
    .collect()
}

pub fn import(json: &str) -> anyhow::Result<Imported> {
    let raw: Value = serde_json::from_str(json).context("this is not a Raw Accel settings file")?;
    let list = |key| raw.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let (first, others) = list("profiles").split_first().context("the file has no curve in it")?;
    let mut profiles = vec![(name(first).to_owned(), profile(first)?)];
    let mut left_out = left_out_defaults(&raw);
    for other in others {
        match profile(other) {
            Ok(profile) => profiles.push((name(other).to_owned(), profile)),
            Err(error) => left_out.push(format!("{error:#}")),
        }
    }
    let devices = list("devices");
    let chosen = |device: &Value| device.get("profile").and_then(Value::as_str).map(str::to_owned);
    if devices.iter().filter_map(chosen).any(|chosen| others.iter().any(|other| name(other) == chosen)) {
        left_out.push("the choice of a profile for each mouse".to_owned());
    }
    Ok(Imported { profiles, mice: devices.iter().filter_map(mouse).collect(), left_out })
}
