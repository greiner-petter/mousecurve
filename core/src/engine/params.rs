//! What the kernel program reads, in its fixed-point units. engine/bpf/params.h mirrors these.
use crate::accel::{AccelArgs, Curve, Profile};
use crate::config::{MouseIdentity, MouseSettings};
use bytemuck::{Pod, Zeroable};

pub const TABLE_STEPS: usize = 64;
const TABLE_OCTAVES: usize = 13;
const TABLE_FIRST_OCTAVE: i32 = -4;
pub const TABLE_ENTRIES: usize = TABLE_OCTAVES * TABLE_STEPS + 1;

pub const NORM_STEPS: usize = 256;
const FILTERS: usize = 3;
const MAX_LOG: f64 = 4096.0;

const Q16: f64 = 65_536.0;
const Q24: f64 = 16_777_216.0;
const Q30: f64 = 1_073_741_824.0;
const NS_PER_SECOND: u64 = 1_000_000_000;
const MAX_SCALE: f64 = 256.0;
const MAX_WEIGHT: f64 = 64.0;
const MAX_DPI_FACTOR: f64 = 16.0;
const MAX_LIMIT_SPEED: f64 = 16_777_216.0;
/// How long mice with an unknown polling rate leave between reports at least, as in params.h.
const MIN_TIME_NS: u64 = 62_500;
const NORMALIZED_DPI: f64 = 1000.0;
pub const MAX_MICE: usize = 256;

const MAX_LP_NORM: f64 = 16.0;
const INPUT_TREND_HALFLIFE: f64 = 1.25;
const OUTPUT_TREND_HALFLIFE: f64 = 0.7;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Filter {
    pub log_q24: [i64; 4],
    pub enabled: u32,
    pub reserved: u32,
}

/// The curve every mouse shares. All zeros is off.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Params {
    pub cos_q30: i64,
    pub sin_q30: i64,
    pub tan_snap_q30: i64,
    pub speed_min_q16: u64,
    pub speed_max_q16: u64,
    pub domain_x_q16: i64,
    pub domain_y_q16: i64,
    pub range_x_q16: i64,
    pub range_y_q16: i64,
    pub out_x_pos_q16: i64,
    pub out_x_neg_q16: i64,
    pub out_y_pos_q16: i64,
    pub out_y_neg_q16: i64,
    pub filters: [Filter; FILTERS],
    pub active: u32,
    pub whole: u32,
    pub table: [[u32; TABLE_ENTRIES]; 2],
    pub norm: [u32; NORM_STEPS + 1],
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
    pub dpi_q16: u64,
    pub time_min_ns: u64,
    pub enabled: u32,
    pub reserved: u32,
}

/// The last report of any mouse.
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

pub fn table_speeds() -> impl Iterator<Item = f64> {
    (0..TABLE_ENTRIES).map(|k| {
        2f64.powi(TABLE_FIRST_OCTAVE + (k / TABLE_STEPS) as i32) * (1.0 + (k % TABLE_STEPS) as f64 / TABLE_STEPS as f64)
    })
}

fn table(args: &AccelArgs) -> [u32; TABLE_ENTRIES] {
    let curve = Curve::new(args);
    let mut table = [0; TABLE_ENTRIES];
    for (entry, speed) in table.iter_mut().zip(table_speeds()) {
        *entry = q16(curve.sensitivity(speed), MAX_SCALE).max(0) as u32;
    }
    table
}

/// max(x, y)·f(min/max) is the Lp norm, with f(t) = (1 + t^p)^(1/p).
fn norm(lp_norm: f64) -> [u32; NORM_STEPS + 1] {
    let max = lp_norm <= 0.0 || lp_norm >= MAX_LP_NORM;
    let mut table = [0; NORM_STEPS + 1];
    for (step, entry) in table.iter_mut().enumerate() {
        let t = step as f64 / NORM_STEPS as f64;
        let factor = if max { 1.0 } else { (1.0 + t.powf(lp_norm)).powf(lp_norm.recip()) };
        *entry = q16(factor, MAX_SCALE) as u32;
    }
    table
}

fn coefficients(halflife: f64) -> (f64, f64) {
    let window = 0.5f64.powf(halflife.recip());
    (window, 1.0 - (1.0 - window).sqrt())
}

fn filter(halflife: f64, trend_halflife: Option<f64>) -> Filter {
    if halflife <= 0.0 {
        return Filter::default();
    }
    let (window, cutoff) = coefficients(halflife);
    // A trend coefficient of 1 keeps the trend at 0.
    let (window_trend, cutoff_trend) = trend_halflife.map_or((1.0, 1.0), coefficients);
    let log = |coefficient: f64| (-coefficient.log2()).clamp(0.0, MAX_LOG);
    Filter {
        log_q24: [window, cutoff, window_trend, cutoff_trend].map(|c| (log(c) * Q24).round() as i64),
        enabled: 1,
        reserved: 0,
    }
}

impl Params {
    pub fn new(profile: &Profile, active: bool) -> Self {
        let rotation = profile.rotation_degrees.to_radians();
        let limited = profile.speed_max > 0.0 && profile.speed_min <= profile.speed_max;
        let speed = |value: f64| q16(value, MAX_LIMIT_SPEED) as u64;
        let (speed_min_q16, speed_max_q16) =
            if limited { (speed(profile.speed_min), speed(profile.speed_max)) } else { (0, u64::MAX) };
        let scale = profile.sensitivity;
        let out = |value: f64| q16(value, MAX_SCALE);
        Self {
            cos_q30: (rotation.cos() * Q30).round() as i64,
            sin_q30: (rotation.sin() * Q30).round() as i64,
            tan_snap_q30: (profile.snap_degrees.clamp(0.0, 45.0).to_radians().tan() * Q30).round() as i64,
            speed_min_q16,
            speed_max_q16,
            domain_x_q16: q16(profile.domain_weights.x, MAX_WEIGHT),
            domain_y_q16: q16(profile.domain_weights.y, MAX_WEIGHT),
            range_x_q16: q16(profile.range_weights.x, MAX_WEIGHT),
            range_y_q16: q16(profile.range_weights.y, MAX_WEIGHT),
            out_x_pos_q16: out(scale),
            out_x_neg_q16: out(scale * profile.lr_ratio),
            out_y_pos_q16: out(scale * profile.yx_ratio),
            out_y_neg_q16: out(scale * profile.yx_ratio * profile.ud_ratio),
            filters: [
                filter(profile.speed.input_smooth_halflife, Some(INPUT_TREND_HALFLIFE)),
                filter(profile.speed.scale_smooth_halflife, None),
                filter(profile.speed.output_smooth_halflife, Some(OUTPUT_TREND_HALFLIFE)),
            ],
            active: u32::from(active),
            whole: u32::from(profile.speed.whole),
            table: [table(&profile.accel_x), table(&profile.accel_y)],
            norm: norm(profile.speed.lp_norm),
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
            dpi_q16: q16(dpi_factor, MAX_DPI_FACTOR) as u64,
            time_min_ns: NS_PER_SECOND.checked_div(u64::from(mouse.polling_rate)).unwrap_or(MIN_TIME_NS),
            enabled: u32::from(mouse.enabled),
            reserved: 0,
        }
    }
}
