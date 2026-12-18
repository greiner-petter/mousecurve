//! Imports the settings.json of Raw Accel, the Windows tool whose curves
//! mousecurve reproduces.

use super::MouseSettings;
use crate::accel::{AccelArgs, CapMode, DeviceTiming, Mode, Profile, SpeedArgs, Vec2};
use anyhow::Context;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum RawMode {
    Classic,
    Jump,
    Natural,
    Synchronous,
    Power,
    Lut,
    #[default]
    Noaccel,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawCapMode {
    InOut,
    Input,
    #[default]
    Output,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
struct RawVec2 {
    x: f64,
    y: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawAccelArgs {
    mode: RawMode,
    #[serde(rename = "Gain / Velocity")]
    gain: bool,
    input_offset: f64,
    output_offset: f64,
    acceleration: f64,
    decay_rate: f64,
    gamma: f64,
    motivity: f64,
    exponent_classic: f64,
    scale: f64,
    exponent_power: f64,
    limit: f64,
    sync_speed: f64,
    smooth: f64,
    #[serde(rename = "Cap / Jump")]
    cap: RawVec2,
    #[serde(rename = "Cap mode")]
    cap_mode: RawCapMode,
    data: Vec<f32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct RawSpeedArgs {
    #[serde(rename = "Whole/combined accel (set false for 'by component' mode)")]
    combine_magnitudes: bool,
    #[serde(rename = "lpNorm")]
    lp_norm: f64,
    #[serde(rename = "Time in ms after which an input is weighted at half its original value.")]
    input_smooth_halflife: f64,
    #[serde(rename = "Time in ms after which scale is weighted at half its original value.")]
    scale_smooth_halflife: f64,
    #[serde(rename = "Time in ms after which an output is weighted at half its original value.")]
    output_smooth_halflife: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct RawProfile {
    name: String,
    #[serde(rename = "Stretches domain for horizontal vs vertical inputs")]
    domain: RawVec2,
    #[serde(rename = "Stretches accel range for horizontal vs vertical inputs")]
    range: RawVec2,
    #[serde(rename = "Whole or horizontal accel parameters")]
    args_x: RawAccelArgs,
    #[serde(rename = "Vertical accel parameters")]
    args_y: RawAccelArgs,
    #[serde(rename = "Input speed calculation parameters")]
    speed: RawSpeedArgs,
    #[serde(rename = "Output DPI")]
    output_dpi: f64,
    #[serde(rename = "Y/X output DPI ratio (vertical sens multiplier)")]
    yx_ratio: f64,
    #[serde(rename = "L/R output DPI ratio (left sens multiplier)")]
    lr_ratio: f64,
    #[serde(rename = "U/D output DPI ratio (up sens multiplier)")]
    ud_ratio: f64,
    #[serde(rename = "Degrees of rotation")]
    rotation: f64,
    #[serde(rename = "Degrees of angle snapping")]
    snap: f64,
    #[serde(rename = "Input Speed Cap")]
    speed_cap: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct RawDeviceConfig {
    disable: bool,
    #[serde(rename = "Use constant time interval based on polling rate")]
    poll_time_lock: bool,
    #[serde(rename = "DPI (normalizes input speed unit: counts/ms -> in/s)")]
    dpi: i64,
    #[serde(rename = "Polling rate Hz (keep at 0 for automatic adjustment)")]
    polling_rate: i64,
    #[serde(rename = "minimumTime")]
    minimum_time: f64,
    #[serde(rename = "maximumTime")]
    maximum_time: f64,
}

impl Default for RawAccelArgs {
    fn default() -> Self {
        RawAccelArgs::from(&AccelArgs::default())
    }
}

impl Default for RawSpeedArgs {
    fn default() -> Self {
        RawProfile::default().speed
    }
}

impl Default for RawProfile {
    fn default() -> Self {
        RawProfile::from(&Profile::default())
    }
}

impl Default for RawDeviceConfig {
    fn default() -> Self {
        let timing = DeviceTiming::default();
        RawDeviceConfig {
            disable: false,
            poll_time_lock: timing.lock_to_polling_rate,
            dpi: i64::from(timing.dpi),
            polling_rate: i64::from(timing.polling_rate),
            minimum_time: timing.time_min_ms,
            maximum_time: timing.time_max_ms,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawDeviceSettings {
    id: String,
    config: RawDeviceConfig,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawSettings {
    profiles: Vec<RawProfile>,
    devices: Vec<RawDeviceSettings>,
}

impl From<RawMode> for Mode {
    fn from(mode: RawMode) -> Self {
        match mode {
            RawMode::Classic => Mode::Classic,
            RawMode::Jump => Mode::Jump,
            RawMode::Natural => Mode::Natural,
            RawMode::Synchronous => Mode::Synchronous,
            RawMode::Power => Mode::Power,
            RawMode::Lut => Mode::Lookup,
            RawMode::Noaccel => Mode::NoAccel,
        }
    }
}

impl From<RawCapMode> for CapMode {
    fn from(mode: RawCapMode) -> Self {
        match mode {
            RawCapMode::InOut => CapMode::InputOutput,
            RawCapMode::Input => CapMode::Input,
            RawCapMode::Output => CapMode::Output,
        }
    }
}

impl From<RawVec2> for Vec2 {
    fn from(v: RawVec2) -> Self {
        Vec2::new(v.x, v.y)
    }
}

impl From<&RawAccelArgs> for AccelArgs {
    fn from(raw: &RawAccelArgs) -> Self {
        let mode = Mode::from(raw.mode);
        let lookup_points = if mode == Mode::Lookup {
            raw.data.as_chunks::<2>().0.iter().map(|&[x, y]| [f64::from(x), f64::from(y)]).collect()
        } else {
            Vec::new()
        };
        AccelArgs {
            mode,
            gain: raw.gain,
            input_offset: raw.input_offset,
            output_offset: raw.output_offset,
            acceleration: raw.acceleration,
            decay_rate: raw.decay_rate,
            gamma: raw.gamma,
            motivity: raw.motivity,
            exponent_classic: raw.exponent_classic,
            scale: raw.scale,
            exponent_power: raw.exponent_power,
            limit: raw.limit,
            sync_speed: raw.sync_speed,
            smooth: raw.smooth,
            growth_rate: AccelArgs::default().growth_rate,
            midpoint: AccelArgs::default().midpoint,
            cap: raw.cap.into(),
            cap_mode: raw.cap_mode.into(),
            lookup_points,
        }
    }
}

impl From<&RawProfile> for Profile {
    fn from(raw: &RawProfile) -> Self {
        Profile {
            domain_weights: raw.domain.into(),
            range_weights: raw.range.into(),
            accel_x: (&raw.args_x).into(),
            accel_y: (&raw.args_y).into(),
            speed: SpeedArgs {
                whole: raw.speed.combine_magnitudes,
                lp_norm: raw.speed.lp_norm,
                input_smooth_halflife: raw.speed.input_smooth_halflife,
                scale_smooth_halflife: raw.speed.scale_smooth_halflife,
                output_smooth_halflife: raw.speed.output_smooth_halflife,
            },
            output_dpi: raw.output_dpi,
            yx_ratio: raw.yx_ratio,
            lr_ratio: raw.lr_ratio,
            ud_ratio: raw.ud_ratio,
            rotation_degrees: raw.rotation,
            snap_degrees: raw.snap,
            speed_min: 0.0,
            speed_max: raw.speed_cap,
        }
    }
}

// The reverse conversions supply Raw Accel's defaults for missing fields.
impl From<Mode> for RawMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Classic => RawMode::Classic,
            Mode::Jump => RawMode::Jump,
            Mode::Natural => RawMode::Natural,
            Mode::Synchronous | Mode::Motivity => RawMode::Synchronous,
            Mode::Power => RawMode::Power,
            Mode::Lookup => RawMode::Lut,
            Mode::NoAccel => RawMode::Noaccel,
        }
    }
}

impl From<CapMode> for RawCapMode {
    fn from(mode: CapMode) -> Self {
        match mode {
            CapMode::InputOutput => RawCapMode::InOut,
            CapMode::Input => RawCapMode::Input,
            CapMode::Output => RawCapMode::Output,
        }
    }
}

impl From<Vec2> for RawVec2 {
    fn from(v: Vec2) -> Self {
        RawVec2 { x: v.x, y: v.y }
    }
}

impl From<&AccelArgs> for RawAccelArgs {
    fn from(args: &AccelArgs) -> Self {
        RawAccelArgs {
            mode: args.mode.into(),
            gain: args.gain,
            input_offset: args.input_offset,
            output_offset: args.output_offset,
            acceleration: args.acceleration,
            decay_rate: args.decay_rate,
            gamma: args.gamma,
            motivity: args.motivity,
            exponent_classic: args.exponent_classic,
            scale: args.scale,
            exponent_power: args.exponent_power,
            limit: args.limit,
            sync_speed: args.sync_speed,
            smooth: args.smooth,
            cap: args.cap.into(),
            cap_mode: args.cap_mode.into(),
            data: args.lookup_points.iter().flat_map(|&[x, y]| [x as f32, y as f32]).collect(),
        }
    }
}

impl From<&Profile> for RawProfile {
    fn from(profile: &Profile) -> Self {
        RawProfile {
            name: String::new(),
            domain: profile.domain_weights.into(),
            range: profile.range_weights.into(),
            args_x: (&profile.accel_x).into(),
            args_y: (&profile.accel_y).into(),
            speed: RawSpeedArgs {
                combine_magnitudes: profile.speed.whole,
                lp_norm: profile.speed.lp_norm,
                input_smooth_halflife: profile.speed.input_smooth_halflife,
                scale_smooth_halflife: profile.speed.scale_smooth_halflife,
                output_smooth_halflife: profile.speed.output_smooth_halflife,
            },
            output_dpi: profile.output_dpi,
            yx_ratio: profile.yx_ratio,
            lr_ratio: profile.lr_ratio,
            ud_ratio: profile.ud_ratio,
            rotation: profile.rotation_degrees,
            snap: profile.snap_degrees,
            speed_cap: profile.speed_max,
        }
    }
}

fn non_negative(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

fn convert_device(raw: &RawDeviceConfig) -> (bool, DeviceTiming) {
    let timing = DeviceTiming {
        dpi: non_negative(raw.dpi),
        polling_rate: non_negative(raw.polling_rate),
        lock_to_polling_rate: raw.poll_time_lock,
        time_min_ms: raw.minimum_time,
        time_max_ms: raw.maximum_time,
    };
    (!raw.disable, timing)
}

fn hex_after(id: &str, key: &str) -> Option<u16> {
    let upper = id.to_ascii_uppercase();
    let start = upper.find(key)? + key.len();
    let digits: String = upper[start..].chars().take_while(char::is_ascii_hexdigit).collect();
    u16::from_str_radix(&digits, 16).ok()
}

fn windows_id_to_match(id: &str) -> Option<(u16, u16)> {
    Some((hex_after(id, "VID_")?, hex_after(id, "PID_")?))
}

/// What a Raw Accel settings file holds, in mousecurve's terms.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    /// Each curve with its name.
    pub profiles: Vec<(String, Profile)>,
    pub mice: Vec<MouseSettings>,
}

pub fn import(json: &str) -> anyhow::Result<Imported> {
    let raw: RawSettings = serde_json::from_str(json).context("this is not a Raw Accel settings file")?;
    let mice = raw
        .devices
        .iter()
        .filter_map(|device| {
            let matcher = windows_id_to_match(&device.id)?;
            let (enabled, timing) = convert_device(&device.config);
            Some(MouseSettings { name: String::new(), vendor: matcher.0, product: matcher.1, enabled, timing })
        })
        .collect();
    let profiles = raw.profiles.iter().map(|raw| (raw.name.clone(), Profile::from(raw))).collect::<Vec<_>>();
    for (name, profile) in &profiles {
        super::check_curve(profile).with_context(|| format!("profile \"{name}\""))?;
    }
    Ok(Imported { profiles, mice })
}
