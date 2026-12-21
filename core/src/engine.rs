use crate::accel::{
    AccelArgs, Curve, DeviceTiming, INPUT_TREND_HALFLIFE, MAX_LP_NORM, OUTPUT_TREND_HALFLIFE, Profile, coefficients,
};
use crate::config::{Config, MouseIdentity};
use anyhow::{Context, bail};
use bytemuck::{Pod, Zeroable};
use libbpf_rs::libbpf_sys::BPF_F_RDONLY;
use libbpf_rs::{MapCore, MapFlags, MapHandle};
use serde::Serialize;
use std::fmt;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub const PIN_ROOT: &str = "/sys/fs/bpf/mousecurve";
pub const HID_DEVICES: &str = "/sys/bus/hid/devices";
const KERNEL_BTF: &str = "/sys/kernel/btf/vmlinux";
const OPS_TYPE: &[u8] = b"\0hid_bpf_ops\0";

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
const NS_PER_MS: f64 = 1e6;
const MAX_SCALE: f64 = 256.0;
const MAX_WEIGHT: f64 = 64.0;
const MAX_DPI_FACTOR: f64 = 16.0;
const MAX_LIMIT_SPEED: f64 = 16_777_216.0;
const MIN_TIME_NS: u64 = 1_000;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Filter {
    pub log_q24: [i64; 4],
    pub enabled: u32,
    pub reserved: u32,
}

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
    pub dpi_q16: u64,
    pub time_min_ns: u64,
    pub time_max_ns: u64,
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

fn filter(halflife: f64, trend_halflife: Option<f64>) -> Filter {
    if halflife <= 0.0 {
        return Filter::default();
    }
    let (window, cutoff) = coefficients(halflife);
    let (window_trend, cutoff_trend) = trend_halflife.map_or((1.0, 1.0), coefficients);
    let log = |coefficient: f64| (-coefficient.log2()).clamp(0.0, MAX_LOG);
    Filter {
        log_q24: [window, cutoff, window_trend, cutoff_trend].map(|c| (log(c) * Q24).round() as i64),
        enabled: 1,
        reserved: 0,
    }
}

impl Params {
    pub fn new(profile: &Profile, timing: &DeviceTiming, active: bool) -> Self {
        let rotation = profile.rotation_degrees.to_radians();
        let limited = profile.speed_max > 0.0 && profile.speed_min <= profile.speed_max;
        let speed = |value: f64| q16(value, MAX_LIMIT_SPEED) as u64;
        let (speed_min_q16, speed_max_q16) =
            if limited { (speed(profile.speed_min), speed(profile.speed_max)) } else { (0, u64::MAX) };
        let dpi_factor = timing.dpi_factor().min(MAX_DPI_FACTOR);
        let (time_min_ms, time_max_ms) = timing.time_range_ms();
        let nanoseconds = |ms: f64| ((ms * NS_PER_MS) as u64).max(MIN_TIME_NS);
        let scale = profile.sensitivity * dpi_factor;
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
            dpi_q16: q16(dpi_factor, MAX_DPI_FACTOR) as u64,
            time_min_ns: nanoseconds(time_min_ms),
            time_max_ns: nanoseconds(time_max_ms),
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

    pub fn for_mouse(config: &Config, identity: &MouseIdentity) -> Self {
        let mouse = config.mouse(identity);
        let timing = mouse.map(|mouse| mouse.timing.clone()).unwrap_or_default();
        let enabled = mouse.is_none_or(|mouse| mouse.enabled);
        Self::new(&config.curve, &timing, config.active && enabled)
    }

    pub fn bytes(&self) -> &[u8] {
        bytemuck::bytes_of(self)
    }

    pub fn pass_through() -> Self {
        Self::new(&Profile::default(), &DeviceTiming::default(), false)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mouse {
    pub device: String,
    #[serde(flatten)]
    pub identity: MouseIdentity,
}

fn uevent_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=')).map(str::to_owned)
}

fn moves_relatively(input: &Path) -> bool {
    let Ok(capabilities) = fs::read_to_string(input.join("capabilities/rel")) else { return false };
    let lowest = capabilities.split_whitespace().last().unwrap_or_default();
    u64::from_str_radix(lowest, 16).is_ok_and(|bits| bits & 0b11 == 0b11)
}

fn input_name(device: &Path) -> Option<String> {
    let inputs = fs::read_dir(device.join("input")).ok()?;
    let input = inputs.flatten().map(|entry| entry.path()).find(|path| moves_relatively(path))?;
    Some(fs::read_to_string(input.join("name")).ok()?.trim_end().to_owned())
}

/// The name matches the input device's, which is what the settings file has always stored.
pub fn identity(device: &str) -> anyhow::Result<MouseIdentity> {
    let path = Path::new(HID_DEVICES).join(device);
    let uevent = fs::read_to_string(path.join("uevent")).with_context(|| format!("reading {device}"))?;
    let id = uevent_value(&uevent, "HID_ID").with_context(|| format!("{device} has no HID_ID"))?;
    let mut parts = id.split(':').skip(1).map(|part| u32::from_str_radix(part, 16).unwrap_or_default() as u16);
    let (vendor, product) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let name = input_name(&path).or_else(|| uevent_value(&uevent, "HID_NAME")).unwrap_or_default();
    Ok(MouseIdentity { name, vendor, product })
}

/// bpffs refuses names with dots, which HID device names have before their id.
pub fn pin_directory(device: &str) -> PathBuf {
    Path::new(PIN_ROOT).join(device.replace('.', "_"))
}

pub fn attached() -> Vec<Mouse> {
    let Ok(entries) = fs::read_dir(PIN_ROOT) else { return Vec::new() };
    let mut mice: Vec<Mouse> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| name.replace('_', "."))
        .map(|device| Mouse { identity: identity(&device).unwrap_or_default(), device })
        .collect();
    mice.sort_by(|a, b| a.device.cmp(&b.device));
    mice
}

#[derive(Debug)]
pub struct NotAtSeat;

impl fmt::Display for NotAtSeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("someone else is using this computer; your curve comes back when you switch back")
    }
}

impl std::error::Error for NotAtSeat {}

/// The engine gives each mouse's maps to the user at the seat; root reaches them anyway.
fn ensure_at_seat(path: &Path) -> anyhow::Result<()> {
    let owner = fs::metadata(path).with_context(|| format!("reading {}", path.display()))?.uid();
    // /proc/self belongs to the effective user, which saves a libc call.
    let me = fs::metadata("/proc/self").context("reading /proc/self")?.uid();
    if me != 0 && me != owner {
        return Err(NotAtSeat.into());
    }
    Ok(())
}

fn open_params(device: &str) -> anyhow::Result<MapHandle> {
    let path = pin_directory(device).join("params");
    ensure_at_seat(&path)?;
    let map = MapHandle::from_pinned_path(&path).with_context(|| format!("opening {}", path.display()))?;
    if map.value_size() as usize != size_of::<Params>() {
        bail!("{device} runs a different version of the engine; reconnect the mouse");
    }
    Ok(map)
}

pub fn write(device: &str, params: &Params) -> anyhow::Result<()> {
    open_params(device)?
        .update(&0u32.to_ne_bytes(), params.bytes(), MapFlags::ANY)
        .with_context(|| format!("updating {device}"))
}

pub fn apply(config: &Config) -> anyhow::Result<usize> {
    let mice = attached();
    for mouse in &mice {
        write(&mouse.device, &Params::for_mouse(config, &mouse.identity))?;
    }
    Ok(mice.len())
}

pub fn reachable(device: &str) -> anyhow::Result<()> {
    open_params(device).map(drop)
}

pub fn stats(device: &str) -> anyhow::Result<Stats> {
    let path = pin_directory(device).join("stats");
    ensure_at_seat(&path)?;
    let map = MapHandle::from_pinned_path_with_file_flags(&path, BPF_F_RDONLY)
        .with_context(|| format!("opening {}", path.display()))?;
    let value = map.lookup(&0u32.to_ne_bytes(), MapFlags::ANY)?.context("the stats map is empty")?;
    if value.len() != size_of::<Stats>() {
        bail!("{device} runs a different version of the engine");
    }
    Ok(bytemuck::pod_read_unaligned(&value))
}

pub fn supported() -> bool {
    fs::read(KERNEL_BTF).is_ok_and(|btf| btf.windows(OPS_TYPE.len()).any(|window| window == OPS_TYPE))
}
