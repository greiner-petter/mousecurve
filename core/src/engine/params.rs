use crate::accel::{AccelArgs, Curve, Profile, Vec2};
use crate::config::{MouseIdentity, MouseSettings};
use bytemuck::{Pod, Zeroable};

const TABLE_STEPS: usize = 64;
const TABLE_OCTAVES: usize = 13;
const TABLE_FIRST_OCTAVE: i32 = -4;
const TABLE_ENTRIES: usize = TABLE_OCTAVES * TABLE_STEPS + 1;

const NORM_STEPS: usize = 256;
const MAX_HALVINGS_PER_MS: f64 = 4096.0;

const Q16: f64 = 65_536.0;
const Q24: f64 = 16_777_216.0;
const Q30: f64 = 1_073_741_824.0;
const NS_PER_SECOND: u64 = 1_000_000_000;
const MAX_SCALE: f64 = 256.0;
const MAX_WEIGHT: f64 = 64.0;
const MAX_DPI_FACTOR: f64 = 16.0;
const MAX_LIMIT_SPEED: f64 = 65_536.0;
const NORMALIZED_DPI: f64 = 1000.0;

const MAX_LP_NORM: f64 = 16.0;
const INPUT_TREND_HALFLIFE: f64 = 1.25;
const OUTPUT_TREND_HALFLIFE: f64 = 0.7;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct AverageSpeed {
    pub total_halvings_per_ms_q24: i64,
    pub trend_halvings_per_ms_q24: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Filter {
    pub window: AverageSpeed,
    pub cutoff: AverageSpeed,
    pub enabled: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Params {
    pub rotation_cos_q30: i64,
    pub rotation_sin_q30: i64,
    pub snap_tan_q30: i64,
    pub speed_min_q24: u64,
    pub speed_max_q24: u64,
    pub domain_weights_q16: [i64; 2],
    pub range_weights_q16: [i64; 2],
    pub right_q16: i64,
    pub left_q16: i64,
    pub down_q16: i64,
    pub up_q16: i64,
    pub speed_filter: Filter,
    pub sensitivity_filter: Filter,
    pub motion_filter: Filter,
    pub active: u32,
    pub whole: u32,
    pub sensitivity_tables_q16: [[u32; TABLE_ENTRIES]; 2],
    pub norm_factors_q16: [u32; NORM_STEPS + 1],
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct MouseId {
    pub vendor: u16,
    pub product: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct MouseParams {
    pub dpi_factor_q24: i64,
    pub report_interval_ns: u64,
    pub enabled: u32,
    pub reserved: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct Stats {
    pub reports: u64,
    pub speed_q16: u64,
}

impl Stats {
    pub fn speed(&self) -> f64 {
        self.speed_q16 as f64 / Q16
    }
}

fn q16(value: f64, limit: f64) -> i64 {
    (value.clamp(-limit, limit) * Q16).round() as i64
}

fn table_speeds() -> impl Iterator<Item = f64> {
    (0..TABLE_ENTRIES).map(|k| {
        2f64.powi(TABLE_FIRST_OCTAVE + (k / TABLE_STEPS) as i32) * (1.0 + (k % TABLE_STEPS) as f64 / TABLE_STEPS as f64)
    })
}

fn sensitivity_table(args: &AccelArgs) -> [u32; TABLE_ENTRIES] {
    let curve = Curve::new(args);
    let mut table = [0; TABLE_ENTRIES];
    for (entry, speed) in table.iter_mut().zip(table_speeds()) {
        *entry = q16(curve.sensitivity(speed), MAX_SCALE).max(0) as u32;
    }
    table
}
fn norm_factors(lp_norm: f64) -> [u32; NORM_STEPS + 1] {
    let only_larger_axis = lp_norm <= 0.0 || lp_norm >= MAX_LP_NORM;
    let mut factors = [0; NORM_STEPS + 1];
    for (step, entry) in factors.iter_mut().enumerate() {
        let ratio = step as f64 / NORM_STEPS as f64;
        let factor = if only_larger_axis { 1.0 } else { (1.0 + ratio.powf(lp_norm)).powf(lp_norm.recip()) };
        *entry = q16(factor, MAX_SCALE) as u32;
    }
    factors
}

fn halvings_per_ms(halflife: f64) -> (f64, f64) {
    let window = halflife.recip();
    let kept_per_ms = 0.5f64.powf(window);
    (window, -(1.0 - (1.0 - kept_per_ms).sqrt()).log2())
}

fn filter(halflife: f64, trend_halflife: Option<f64>) -> Filter {
    if halflife <= 0.0 {
        return Filter::default();
    }
    let average = |total: f64, trend: f64| {
        let q24 = |halvings: f64| (halvings.clamp(0.0, MAX_HALVINGS_PER_MS) * Q24).round() as i64;
        AverageSpeed { total_halvings_per_ms_q24: q24(total), trend_halvings_per_ms_q24: q24(trend) }
    };
    let (window, cutoff) = halvings_per_ms(halflife);
    let (window_trend, cutoff_trend) = trend_halflife.map_or((0.0, 0.0), halvings_per_ms);
    Filter { window: average(window, window_trend), cutoff: average(cutoff, cutoff_trend), enabled: 1, reserved: 0 }
}

impl Params {
    pub fn new(profile: &Profile, active: bool) -> Self {
        let rotation = profile.rotation_degrees.to_radians();
        let snap = profile.snap_degrees.clamp(0.0, 45.0).to_radians();
        let q30 = |value: f64| (value * Q30).round() as i64;
        let speed = |value: f64| (value.clamp(0.0, MAX_LIMIT_SPEED) * Q24).round() as u64;
        let limited = profile.speed_max > 0.0 && profile.speed_min <= profile.speed_max;
        let weights = |weights: Vec2| weights.to_array().map(|weight| q16(weight, MAX_WEIGHT));
        let horizontal = profile.sensitivity;
        let vertical = profile.sensitivity * profile.yx_ratio;
        Self {
            rotation_cos_q30: q30(rotation.cos()),
            rotation_sin_q30: q30(rotation.sin()),
            snap_tan_q30: q30(snap.tan()),
            speed_min_q24: if limited { speed(profile.speed_min) } else { 0 },
            speed_max_q24: if limited { speed(profile.speed_max) } else { u64::MAX },
            domain_weights_q16: weights(profile.domain_weights),
            range_weights_q16: weights(profile.range_weights),
            right_q16: q16(horizontal, MAX_SCALE),
            left_q16: q16(horizontal * profile.lr_ratio, MAX_SCALE),
            down_q16: q16(vertical, MAX_SCALE),
            up_q16: q16(vertical * profile.ud_ratio, MAX_SCALE),
            speed_filter: filter(profile.speed.input_smooth_halflife, Some(INPUT_TREND_HALFLIFE)),
            sensitivity_filter: filter(profile.speed.scale_smooth_halflife, None),
            motion_filter: filter(profile.speed.output_smooth_halflife, Some(OUTPUT_TREND_HALFLIFE)),
            active: u32::from(active),
            whole: u32::from(profile.speed.whole),
            sensitivity_tables_q16: [sensitivity_table(&profile.accel_x), sensitivity_table(&profile.accel_y)],
            norm_factors_q16: norm_factors(profile.speed.lp_norm),
            reserved: 0,
        }
    }
}

impl From<&MouseIdentity> for MouseId {
    fn from(identity: &MouseIdentity) -> Self {
        Self { vendor: identity.vendor, product: identity.product }
    }
}

impl From<&MouseSettings> for MouseParams {
    fn from(mouse: &MouseSettings) -> Self {
        let dpi_factor = if mouse.dpi > 0 { NORMALIZED_DPI / f64::from(mouse.dpi) } else { 1.0 };
        Self {
            dpi_factor_q24: (dpi_factor.min(MAX_DPI_FACTOR) * Q24).round() as i64,
            report_interval_ns: NS_PER_SECOND.checked_div(u64::from(mouse.polling_rate)).unwrap_or(0),
            enabled: u32::from(mouse.enabled),
            reserved: 0,
        }
    }
}
