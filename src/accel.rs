//! Acceleration curves and the per-event modifier.
//!
//! The curve math is a port of Raw Accel 1.7.1 (MIT, https://github.com/a1xd/rawaccel),
//! plus the legacy "Motivity" mode from Raw Accel 1.6.1. Speeds are in counts per
//! millisecond (one count/ms equals one inch per second at 1000 DPI).

use serde::{Deserialize, Serialize};

// ---- settings ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Classic,
    Jump,
    Natural,
    Synchronous,
    Power,
    Lookup,
    /// Raw Accel 1.6.1 "Motivity" (log-log sigmoid), replaced by Synchronous in 1.7.
    Motivity,
    #[default]
    #[serde(alias = "no_accel", alias = "none")]
    Noaccel,
}

impl Mode {
    pub const ALL: [Mode; 8] = [
        Mode::Noaccel,
        Mode::Classic,
        Mode::Natural,
        Mode::Synchronous,
        Mode::Motivity,
        Mode::Power,
        Mode::Jump,
        Mode::Lookup,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Classic => "Classic",
            Mode::Jump => "Jump",
            Mode::Natural => "Natural",
            Mode::Synchronous => "Synchronous",
            Mode::Power => "Power",
            Mode::Lookup => "Lookup table",
            Mode::Motivity => "Motivity (Raw Accel 1.6)",
            Mode::Noaccel => "No acceleration",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CapMode {
    /// Cap at an input/output point.
    InputOutput,
    /// Cap at an input speed.
    Input,
    /// Cap at an output sensitivity/gain.
    #[default]
    Output,
}

/// Parameters of one curve, with Raw Accel's defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccelArgs {
    pub mode: Mode,
    /// Shape the gain (slope of output speed) instead of the sensitivity.
    pub gain: bool,
    pub input_offset: f64,
    pub output_offset: f64,
    pub acceleration: f64,
    pub decay_rate: f64,
    pub gamma: f64,
    pub motivity: f64,
    pub exponent_classic: f64,
    pub scale: f64,
    pub exponent_power: f64,
    pub limit: f64,
    pub sync_speed: f64,
    pub smooth: f64,
    /// Legacy Motivity growth rate (Raw Accel 1.6).
    pub growth_rate: f64,
    /// Legacy Motivity midpoint (Raw Accel 1.6).
    pub midpoint: f64,
    /// Cap as (input speed, output) point.
    pub cap: [f64; 2],
    pub cap_mode: CapMode,
    /// Lookup table points (input speed, sensitivity or output speed with gain).
    pub lut: Vec<[f64; 2]>,
}

impl Default for AccelArgs {
    fn default() -> Self {
        Self {
            mode: Mode::Noaccel,
            gain: true,
            input_offset: 0.0,
            output_offset: 0.0,
            acceleration: 0.005,
            decay_rate: 0.1,
            gamma: 1.0,
            motivity: 1.5,
            exponent_classic: 2.0,
            scale: 1.0,
            exponent_power: 0.05,
            limit: 1.5,
            sync_speed: 5.0,
            smooth: 0.5,
            growth_rate: 1.0,
            midpoint: 5.0,
            cap: [15.0, 1.5],
            cap_mode: CapMode::Output,
            lut: vec![[1.0, 1.0], [10.0, 1.0]],
        }
    }
}

/// Everything around the curve: sensitivity, rotation, smoothing, ...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Output multiplier (Raw Accel 1.7's output DPI / 1000).
    pub sensitivity: f64,
    /// Mouse DPI to normalize speeds to 1000 DPI. 0 = off (speeds in counts/ms).
    pub input_dpi: f64,
    pub yx_ratio: f64,
    /// Extra multiplier for leftward movement.
    pub left_ratio: f64,
    /// Extra multiplier for upward movement.
    pub up_ratio: f64,
    pub rotation_degrees: f64,
    pub angle_snap_degrees: f64,
    /// Lp norm of the speed: 2 = euclidean, >= 16 = max of x and y.
    pub lp_norm: f64,
    pub domain_weights: [f64; 2],
    pub range_weights: [f64; 2],
    pub speed_min: f64,
    /// 0 = no speed clamp.
    pub speed_max: f64,
    pub input_smooth_halflife: f64,
    pub scale_smooth_halflife: f64,
    pub output_smooth_halflife: f64,
    /// Clamp for the time between reports, in ms.
    pub time_min: f64,
    pub time_max: f64,
    pub accel: AccelArgs,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            sensitivity: 1.0,
            input_dpi: 0.0,
            yx_ratio: 1.0,
            left_ratio: 1.0,
            up_ratio: 1.0,
            rotation_degrees: 0.0,
            angle_snap_degrees: 0.0,
            lp_norm: 2.0,
            domain_weights: [1.0, 1.0],
            range_weights: [1.0, 1.0],
            speed_min: 0.0,
            speed_max: 0.0,
            input_smooth_halflife: 0.0,
            scale_smooth_halflife: 0.0,
            output_smooth_halflife: 0.0,
            time_min: 1000.0 / 8000.0 / 2.0,
            time_max: 100.0,
            accel: AccelArgs::default(),
        }
    }
}

impl Profile {
    /// Check the values a curve needs; returns a message for the user.
    pub fn validate(&self) -> Result<(), String> {
        let a = &self.accel;
        let pos = |v: f64, n: &str| if v > 0.0 && v.is_finite() { Ok(()) } else { Err(format!("{n} must be > 0")) };
        pos(self.sensitivity, "sensitivity")?;
        pos(self.yx_ratio, "Y/X ratio")?;
        pos(self.time_min, "minimum time")?;
        if self.time_max < self.time_min {
            return Err("maximum time must be >= minimum time".into());
        }
        match a.mode {
            Mode::Classic => {
                if a.exponent_classic <= 1.0 {
                    return Err("classic exponent must be > 1".into());
                }
                if a.cap_mode != CapMode::InputOutput {
                    pos(a.acceleration, "acceleration")?;
                }
            }
            Mode::Natural => {
                pos(a.decay_rate, "decay rate")?;
                if a.limit == 1.0 {
                    return Err("natural limit must not be 1".into());
                }
            }
            Mode::Synchronous => {
                if a.motivity <= 1.0 {
                    return Err("motivity must be > 1".into());
                }
                pos(a.gamma, "gamma")?;
                pos(a.sync_speed, "sync speed")?;
                if !(0.0..=1.0).contains(&a.smooth) {
                    return Err("smooth must be between 0 and 1".into());
                }
            }
            Mode::Motivity => {
                if a.motivity <= 1.0 {
                    return Err("motivity must be > 1".into());
                }
                pos(a.midpoint, "midpoint")?;
            }
            Mode::Power => {
                pos(a.exponent_power, "power exponent")?;
                pos(a.scale, "scale")?;
            }
            Mode::Jump => {
                if !(0.0..=1.0).contains(&a.smooth) {
                    return Err("smooth must be between 0 and 1".into());
                }
                pos(a.cap[0], "jump input")?;
            }
            Mode::Lookup => {
                if a.lut.len() < 2 {
                    return Err("lookup table needs at least 2 points".into());
                }
                if a.lut.windows(2).any(|w| w[1][0] <= w[0][0]) || a.lut[0][0] <= 0.0 {
                    return Err("lookup table x values must be positive and increasing".into());
                }
            }
            Mode::Noaccel => {}
        }
        Ok(())
    }
}

// ---- small helpers (Raw Accel utility.hpp) ---------------------------------

/// Raw Accel's lerp: clamps toward b when t is outside [0, 1] in the "wrong" direction.
fn ra_lerp(a: f64, b: f64, t: f64) -> f64 {
    let x = a + t * (b - a);
    if (t > 1.0) == (a < b) { x.max(b) } else { x.min(b) }
}

fn ilogb(x: f64) -> i32 {
    // exponent of x as in C ilogb, for positive finite x
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 {
        // subnormal
        if x == 0.0 { return i32::MIN; }
        return (x * 2f64.powi(54)).log2().floor() as i32 - 54;
    }
    exp - 1023
}

fn scalbn(x: f64, n: i32) -> f64 {
    x * 2f64.powi(n)
}

// ---- velocity lookup table used by the gain versions of sigmoid curves -----

const LUT_START: i32 = -3;
const LUT_STOP: i32 = 9;
const LUT_NUM: i32 = 8;

#[derive(Clone, Debug)]
struct VelocityLut {
    data: Vec<f32>,
}

impl VelocityLut {
    /// Integrates `f` (a sensitivity used as gain) into output velocity, like Raw Accel.
    fn integrate(f: impl Fn(f64) -> f64) -> Self {
        let mut data = Vec::new();
        let mut sum = 0.0;
        let mut a = 0.0;
        let mut step = |b: f64, sum: &mut f64, a: &mut f64| {
            let interval = (b - *a) / 2.0;
            for i in 1..=2 {
                *sum += f(*a + i as f64 * interval) * interval;
            }
            *a = b;
            *sum
        };
        for e in 0..(LUT_STOP - LUT_START) {
            let exp_scale = scalbn(1.0, e + LUT_START) / LUT_NUM as f64;
            for i in 0..LUT_NUM {
                let x = (i + LUT_NUM) as f64 * exp_scale;
                data.push(step(x, &mut sum, &mut a) as f32);
            }
        }
        data.push(step(scalbn(1.0, LUT_STOP), &mut sum, &mut a) as f32);
        Self { data }
    }

    fn eval(&self, x: f64) -> f64 {
        let size = self.data.len() as i32;
        if x > 0.0 {
            let e = ilogb(x).min(LUT_STOP - 1);
            if e >= LUT_START {
                let idx_int = e - LUT_START;
                let idx_frac = scalbn(x, -e) - 1.0;
                let idx_f = LUT_NUM as f64 * (idx_int as f64 + idx_frac);
                let idx = (idx_f as i32).min(size - 2) as usize;
                let y = ra_lerp(self.data[idx] as f64, self.data[idx + 1] as f64, idx_f - idx as f64);
                return y / x;
            }
        }
        self.data[0] as f64 / scalbn(1.0, LUT_START)
    }
}

// ---- curves -----------------------------------------------------------------

#[derive(Clone, Debug)]
enum Curve {
    NoAccel,
    ClassicLegacy { accel_raised: f64, cap: f64, sign: f64, offset: f64, power: f64 },
    ClassicGain { accel_raised: f64, cap: [f64; 2], constant: f64, sign: f64, offset: f64, power: f64 },
    JumpLegacy(JumpBase),
    JumpGain(JumpBase, f64),
    NaturalLegacy { offset: f64, accel: f64, limit: f64 },
    NaturalGain { offset: f64, accel: f64, limit: f64, constant: f64 },
    PowerLegacy(PowerBase, f64),
    PowerGain(PowerBase, [f64; 2], f64),
    SyncLegacy(Activation),
    MotivityLegacy(LogLogSigmoid),
    Lut(VelocityLut),
    Lookup { points: Vec<[f64; 2]>, velocity: bool },
}

#[derive(Clone, Debug)]
struct JumpBase {
    step: [f64; 2],
    smooth_rate: f64,
}

impl JumpBase {
    fn new(a: &AccelArgs) -> Self {
        let step = [a.cap[0], a.cap[1] - 1.0];
        let rate_inverse = a.smooth * step[0];
        let smooth_rate = if rate_inverse < 1.0 { 0.0 } else { 2.0 * std::f64::consts::PI / rate_inverse };
        Self { step, smooth_rate }
    }
    fn is_smooth(&self) -> bool {
        self.smooth_rate != 0.0
    }
    fn decay(&self, x: f64) -> f64 {
        (self.smooth_rate * (self.step[0] - x)).exp()
    }
    fn smooth(&self, x: f64) -> f64 {
        self.step[1] / (1.0 + self.decay(x))
    }
    fn smooth_antideriv(&self, x: f64) -> f64 {
        self.step[1] * (x + (1.0 + self.decay(x)).ln() / self.smooth_rate)
    }
}

#[derive(Clone, Debug)]
struct PowerBase {
    offset: [f64; 2],
    scale: f64,
    constant: f64,
    exponent: f64,
}

impl PowerBase {
    fn new(a: &AccelArgs) -> Self {
        let n = a.exponent_power;
        let scale;
        if a.cap_mode != CapMode::InputOutput {
            scale = a.scale;
        } else if a.gain {
            scale = (a.cap[1] / (n + 1.0)).powf(1.0 / n) / a.cap[0];
        } else {
            // legacy + io cap: offset ignored (circular dependency), constant = 0
            let scale = (a.cap[1] - 0.0 / a.cap[0]).powf(1.0 / n) / a.cap[0];
            return Self { offset: [0.0, 0.0], scale, constant: 0.0, exponent: n };
        }
        let ox = Self::gain_inverse(a.output_offset, n, scale);
        let oy = a.output_offset;
        Self { offset: [ox, oy], scale, constant: ox * oy * n / (n + 1.0), exponent: n }
    }
    fn base_fn(&self, x: f64) -> f64 {
        if x <= self.offset[0] { self.offset[1] } else { (self.scale * x).powf(self.exponent) + self.constant / x }
    }
    fn gain(input: f64, power: f64, scale: f64) -> f64 {
        (power + 1.0) * (input * scale).powf(power)
    }
    fn gain_inverse(gain: f64, power: f64, scale: f64) -> f64 {
        (gain / (power + 1.0)).powf(1.0 / power) / scale
    }
}

/// Raw Accel 1.7 synchronous activation (legacy form).
#[derive(Clone, Debug)]
struct Activation {
    log_motivity: f64,
    gamma_const: f64,
    log_syncspeed: f64,
    syncspeed: f64,
    sharpness: f64,
    sharpness_recip: f64,
    linear_clamp: bool,
    min_sens: f64,
    max_sens: f64,
}

impl Activation {
    fn new(a: &AccelArgs) -> Self {
        let log_motivity = a.motivity.ln();
        let sharpness = if a.smooth == 0.0 { 16.0 } else { 0.5 / a.smooth };
        Self {
            log_motivity,
            gamma_const: a.gamma / log_motivity,
            log_syncspeed: a.sync_speed.ln(),
            syncspeed: a.sync_speed,
            sharpness,
            sharpness_recip: 1.0 / sharpness,
            linear_clamp: sharpness >= 16.0,
            min_sens: 1.0 / a.motivity,
            max_sens: a.motivity,
        }
    }
    fn eval(&self, x: f64) -> f64 {
        if self.linear_clamp {
            let log_space = self.gamma_const * (x.ln() - self.log_syncspeed);
            if log_space < -1.0 {
                return self.min_sens;
            }
            if log_space > 1.0 {
                return self.max_sens;
            }
            return (log_space * self.log_motivity).exp();
        }
        if x == self.syncspeed {
            return 1.0;
        }
        let log_diff = x.ln() - self.log_syncspeed;
        if log_diff > 0.0 {
            let log_space = self.gamma_const * log_diff;
            let exponent = log_space.powf(self.sharpness).tanh().powf(self.sharpness_recip);
            (exponent * self.log_motivity).exp()
        } else {
            let log_space = -self.gamma_const * log_diff;
            let exponent = -log_space.powf(self.sharpness).tanh().powf(self.sharpness_recip);
            (exponent * self.log_motivity).exp()
        }
    }
}

/// Raw Accel 1.6.1 motivity (legacy form).
#[derive(Clone, Debug)]
struct LogLogSigmoid {
    accel: f64,
    motivity: f64,
    midpoint: f64,
    constant: f64,
}

impl LogLogSigmoid {
    fn new(a: &AccelArgs) -> Self {
        let motivity = 2.0 * a.motivity.ln();
        Self { accel: a.growth_rate.exp(), motivity, midpoint: a.midpoint.ln(), constant: -motivity / 2.0 }
    }
    fn eval(&self, x: f64) -> f64 {
        let denom = (self.accel * (self.midpoint - x.ln())).exp() + 1.0;
        (self.motivity / denom + self.constant).exp()
    }
}

impl Curve {
    fn new(a: &AccelArgs) -> Self {
        match a.mode {
            Mode::Noaccel => Curve::NoAccel,
            Mode::Classic => Self::classic(a),
            Mode::Jump => {
                let base = JumpBase::new(a);
                if a.gain {
                    let c = if base.is_smooth() { -base.smooth_antideriv(0.0) } else { 0.0 };
                    Curve::JumpGain(base, c)
                } else {
                    Curve::JumpLegacy(base)
                }
            }
            Mode::Natural => {
                let offset = a.input_offset;
                let limit = a.limit - 1.0;
                let accel = a.decay_rate / limit.abs();
                if a.gain {
                    Curve::NaturalGain { offset, accel, limit, constant: -limit / accel }
                } else {
                    Curve::NaturalLegacy { offset, accel, limit }
                }
            }
            Mode::Power => Self::power(a),
            Mode::Synchronous => {
                let act = Activation::new(a);
                if a.gain { Curve::Lut(VelocityLut::integrate(|x| act.eval(x))) } else { Curve::SyncLegacy(act) }
            }
            Mode::Motivity => {
                let sig = LogLogSigmoid::new(a);
                if a.gain { Curve::Lut(VelocityLut::integrate(|x| sig.eval(x))) } else { Curve::MotivityLegacy(sig) }
            }
            Mode::Lookup => Curve::Lookup { points: a.lut.clone(), velocity: a.gain },
        }
    }

    fn classic(a: &AccelArgs) -> Self {
        let p = a.exponent_classic;
        let off = a.input_offset;
        let base_fn = |x: f64, accel_raised: f64| accel_raised * (x - off).powf(p) / x;
        let base_accel = |x: f64, y: f64| (x * y * (x - off).powf(-p)).powf(1.0 / (p - 1.0));
        if !a.gain {
            let mut cap = f64::MAX;
            let mut sign = 1.0;
            let accel_raised;
            match a.cap_mode {
                CapMode::InputOutput => {
                    cap = a.cap[1] - 1.0;
                    if cap < 0.0 {
                        cap = -cap;
                        sign = -sign;
                    }
                    accel_raised = base_accel(a.cap[0], cap).powf(p - 1.0);
                }
                CapMode::Input => {
                    accel_raised = a.acceleration.powf(p - 1.0);
                    if a.cap[0] > 0.0 {
                        cap = base_fn(a.cap[0], accel_raised);
                    }
                }
                CapMode::Output => {
                    accel_raised = a.acceleration.powf(p - 1.0);
                    if a.cap[1] > 0.0 {
                        cap = a.cap[1] - 1.0;
                        if cap < 0.0 {
                            cap = -cap;
                            sign = -sign;
                        }
                    }
                }
            }
            return Curve::ClassicLegacy { accel_raised, cap, sign, offset: off, power: p };
        }
        let gain = |x: f64, accel: f64| p * (accel * (x - off)).powf(p - 1.0);
        let gain_inverse = |y: f64, accel: f64| (accel * off + (y / p).powf(1.0 / (p - 1.0))) / accel;
        let gain_accel = |x: f64, y: f64| -(y / p).powf(1.0 / (p - 1.0)) / (off - x);
        let mut cap = [f64::MAX, f64::MAX];
        let mut constant = 0.0;
        let mut sign = 1.0;
        let accel_raised;
        match a.cap_mode {
            CapMode::InputOutput => {
                cap = [a.cap[0], a.cap[1] - 1.0];
                if cap[1] < 0.0 {
                    cap[1] = -cap[1];
                    sign = -sign;
                }
                accel_raised = gain_accel(cap[0], cap[1]).powf(p - 1.0);
                constant = (base_fn(cap[0], accel_raised) - cap[1]) * cap[0];
            }
            CapMode::Input => {
                accel_raised = a.acceleration.powf(p - 1.0);
                if a.cap[0] > 0.0 {
                    cap = [a.cap[0], gain(a.cap[0], a.acceleration)];
                    constant = (base_fn(cap[0], accel_raised) - cap[1]) * cap[0];
                }
            }
            CapMode::Output => {
                accel_raised = a.acceleration.powf(p - 1.0);
                if a.cap[1] > 0.0 {
                    cap[1] = a.cap[1] - 1.0;
                    if cap[1] == 0.0 {
                        cap[0] = 0.0;
                    } else {
                        if cap[1] < 0.0 {
                            cap[1] = -cap[1];
                            sign = -sign;
                        }
                        cap[0] = gain_inverse(cap[1], a.acceleration);
                        constant = (base_fn(cap[0], accel_raised) - cap[1]) * cap[0];
                    }
                }
            }
        }
        Curve::ClassicGain { accel_raised, cap, constant, sign, offset: off, power: p }
    }

    fn power(a: &AccelArgs) -> Self {
        let base = PowerBase::new(a);
        let n = a.exponent_power;
        if !a.gain {
            let cap = match a.cap_mode {
                CapMode::InputOutput => a.cap[1],
                CapMode::Input if a.cap[0] > 0.0 => base.base_fn(a.cap[0]),
                CapMode::Output if a.cap[1] > 0.0 => a.cap[1],
                _ => f64::MAX,
            };
            return Curve::PowerLegacy(base, cap);
        }
        let mut cap = [f64::MAX, f64::MAX];
        match a.cap_mode {
            CapMode::InputOutput => cap = a.cap,
            CapMode::Input => {
                if a.cap[0] > 0.0 {
                    if a.cap[0] <= base.offset[0] {
                        let oy = base.offset[1];
                        return Curve::PowerGain(base, [0.0, oy], 0.0);
                    }
                    cap = [a.cap[0], PowerBase::gain(a.cap[0], n, base.scale)];
                }
            }
            CapMode::Output => {
                if a.cap[1] > 0.0 {
                    cap = [PowerBase::gain_inverse(a.cap[1], n, base.scale), a.cap[1]];
                }
            }
        }
        let constant_b = (base.base_fn(cap[0]) - cap[1]) * cap[0];
        Curve::PowerGain(base, cap, constant_b)
    }

    /// Sensitivity multiplier at speed x (before range weight).
    fn eval(&self, x: f64) -> f64 {
        match self {
            Curve::NoAccel => 1.0,
            Curve::ClassicLegacy { accel_raised, cap, sign, offset, power } => {
                if x <= *offset {
                    return 1.0;
                }
                sign * (accel_raised * (x - offset).powf(*power) / x).min(*cap) + 1.0
            }
            Curve::ClassicGain { accel_raised, cap, constant, sign, offset, power } => {
                if x <= *offset {
                    return 1.0;
                }
                let out = if x < cap[0] { accel_raised * (x - offset).powf(*power) / x } else { constant / x + cap[1] };
                sign * out + 1.0
            }
            Curve::JumpLegacy(b) => {
                if b.is_smooth() {
                    b.smooth(x) + 1.0
                } else if x < b.step[0] {
                    1.0
                } else {
                    1.0 + b.step[1]
                }
            }
            Curve::JumpGain(b, c) => {
                if x <= 0.0 {
                    return 1.0;
                }
                if b.is_smooth() {
                    return 1.0 + (b.smooth_antideriv(x) + c) / x;
                }
                if x < b.step[0] { 1.0 } else { 1.0 + b.step[1] * (x - b.step[0]) / x }
            }
            Curve::NaturalLegacy { offset, accel, limit } => {
                if x <= *offset {
                    return 1.0;
                }
                let offset_x = offset - x;
                let decay = (accel * offset_x).exp();
                limit * (1.0 - (offset - decay * offset_x) / x) + 1.0
            }
            Curve::NaturalGain { offset, accel, limit, constant } => {
                if x <= *offset {
                    return 1.0;
                }
                let offset_x = offset - x;
                let decay = (accel * offset_x).exp();
                let out = limit * (decay / accel - offset_x) + constant;
                out / x + 1.0
            }
            Curve::PowerLegacy(b, cap) => b.base_fn(x).min(*cap),
            Curve::PowerGain(b, cap, cb) => {
                if x < cap[0] { b.base_fn(x) } else { cap[1] + cb / x }
            }
            Curve::SyncLegacy(act) => act.eval(x),
            Curve::MotivityLegacy(sig) => sig.eval(x),
            Curve::Lut(lut) => lut.eval(x),
            Curve::Lookup { points, velocity } => lookup_eval(points, *velocity, x),
        }
    }
}

fn lookup_eval(points: &[[f64; 2]], velocity: bool, x: f64) -> f64 {
    if x <= 0.0 || points.is_empty() {
        return if points.is_empty() { 1.0 } else { 0.0 };
    }
    // first point with p.x >= x
    let idx = points.partition_point(|p| p[0] < x);
    if idx < points.len() && points[idx][0] == x {
        let y = points[idx][1];
        return if velocity { y / x } else { y };
    }
    if idx > 0 && idx < points.len() {
        let (a, b) = (points[idx - 1], points[idx]);
        let t = (x - a[0]) / (b[0] - a[0]);
        let y = ra_lerp(a[1], b[1], t);
        return if velocity { y / x } else { y };
    }
    if idx >= points.len() {
        // Raw Accel's binary search ends at the second to last point and extrapolates
        // with the last segment, clamped by its lerp.
        let n = points.len();
        if n >= 2 {
            let (a, b) = (points[n - 2], points[n - 1]);
            let t = (x - a[0]) / (b[0] - a[0]);
            let y = ra_lerp(a[1], b[1], t);
            return if velocity { y / x } else { y };
        }
    }
    let y = points[0][1];
    if velocity { y / points[0][0] } else { y }
}

// ---- smoothing (Raw Accel 1.7.1) ---------------------------------------------

#[derive(Clone, Debug, Default)]
struct SimpleEma {
    wc: f64,
    cc: f64,
    wt: f64,
    ct: f64,
}

impl SimpleEma {
    fn new(half_life: f64) -> Self {
        let wc = if half_life > 0.0 { 0.5f64.powf(1.0 / half_life) } else { 0.0 };
        Self { wc, cc: 1.0 - (1.0 - wc).sqrt(), wt: 0.0, ct: 0.0 }
    }
    fn smooth(&mut self, v: f64, time: f64) -> f64 {
        let w = 1.0 - self.wc.powf(time);
        let c = 1.0 - self.cc.powf(time);
        self.wt += w * (v - self.wt);
        self.ct += c * (v - self.ct);
        self.wt.min(self.ct)
    }
}

#[derive(Clone, Debug, Default)]
struct LinearEma {
    wc: f64,
    cc: f64,
    wtc: f64,
    ctc: f64,
    wt: f64,
    ct: f64,
    wtt: f64,
    ctt: f64,
}

impl LinearEma {
    const TREND_DAMPENING: f64 = 0.75;
    fn new(half_life: f64, trend_half_life: f64) -> Self {
        let wc = if half_life > 0.0 { 0.5f64.powf(1.0 / half_life) } else { 0.0 };
        let wtc = if trend_half_life > 0.0 { 0.5f64.powf(1.0 / trend_half_life) } else { 0.0 };
        Self { wc, cc: 1.0 - (1.0 - wc).sqrt(), wtc, ctc: 1.0 - (1.0 - wtc).sqrt(), ..Default::default() }
    }
    fn smooth(&mut self, v: f64, time: f64) -> f64 {
        let w = 1.0 - self.wc.powf(time);
        let c = 1.0 - self.cc.powf(time);
        let wt = 1.0 - self.wtc.powf(time);
        let ct = 1.0 - self.ctc.powf(time);
        let (old_w, old_c) = (self.wt, self.ct);
        self.wtt *= Self::TREND_DAMPENING;
        self.ctt *= Self::TREND_DAMPENING;
        self.wt += self.wtt * time;
        self.ct += self.ctt * time;
        self.wt += w * (v - self.wt);
        self.ct += c * (v - self.ct);
        self.wt = self.wt.max(0.0);
        self.ct = self.ct.max(0.0);
        let nw = if time > 0.0 { (self.wt - old_w) / time } else { 0.0 };
        let nc = if time > 0.0 { (self.ct - old_c) / time } else { 0.0 };
        self.wtt += wt * (nw - self.wtt);
        self.ctt += ct * (nc - self.ctt);
        self.wt.min(self.ct)
    }
}

// ---- modifier -----------------------------------------------------------------

/// Applies a profile to mouse movement. Holds smoothing state, so use one per device.
#[derive(Clone, Debug)]
pub struct Modifier {
    p: Profile,
    curve: Curve,
    dpi_factor: f64,
    rot: [f64; 2],
    input_smoother: Option<LinearEma>,
    scale_smoother: Option<SimpleEma>,
    output_smoother: Option<LinearEma>,
}

impl Modifier {
    pub fn new(p: &Profile) -> Self {
        let r = p.rotation_degrees.to_radians();
        Self {
            curve: Curve::new(&p.accel),
            dpi_factor: if p.input_dpi > 0.0 { 1000.0 / p.input_dpi } else { 1.0 },
            rot: [r.cos(), r.sin()],
            input_smoother: (p.input_smooth_halflife > 0.0).then(|| LinearEma::new(p.input_smooth_halflife, 1.25)),
            scale_smoother: (p.scale_smooth_halflife > 0.0).then(|| SimpleEma::new(p.scale_smooth_halflife)),
            output_smoother: (p.output_smooth_halflife > 0.0).then(|| LinearEma::new(p.output_smooth_halflife, 0.7)),
            p: p.clone(),
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.p
    }

    /// Sensitivity multiplier for an input speed (counts/ms after DPI normalization),
    /// including the range weight, without sensitivity. For plotting.
    pub fn curve_at(&self, speed: f64) -> f64 {
        1.0 + (self.curve.eval(speed) - 1.0) * self.p.range_weights[0]
    }

    pub fn clamp_time(&self, ms: f64) -> f64 {
        ms.clamp(self.p.time_min, self.p.time_max)
    }

    /// Modify one report's movement. `time` is the clamped time since the last report in ms.
    pub fn modify(&mut self, input: [f64; 2], time: f64) -> [f64; 2] {
        let p = &self.p;
        let [mut x, mut y] = input;
        let ips_factor = self.dpi_factor / time;
        let mut reference_angle = 0.0;

        if p.rotation_degrees != 0.0 {
            let (c, s) = (self.rot[0], self.rot[1]);
            (x, y) = (x * c - y * s, x * s + y * c);
        }

        let directional = p.range_weights[0] != p.range_weights[1];
        if (p.angle_snap_degrees != 0.0 || directional) && y != 0.0 {
            if x == 0.0 {
                reference_angle = std::f64::consts::FRAC_PI_2;
            } else {
                reference_angle = (y / x).abs().atan();
                if p.angle_snap_degrees != 0.0 {
                    let snap = p.angle_snap_degrees.to_radians();
                    let mag = x.hypot(y);
                    if reference_angle > std::f64::consts::FRAC_PI_2 - snap {
                        reference_angle = std::f64::consts::FRAC_PI_2;
                        (x, y) = (0.0, mag.copysign(y));
                    } else if reference_angle < snap {
                        reference_angle = 0.0;
                        (x, y) = (mag.copysign(x), 0.0);
                    }
                }
            }
        }

        if p.speed_max > 0.0 && p.speed_min <= p.speed_max {
            let speed = x.hypot(y) * ips_factor;
            if speed > 0.0 {
                let ratio = speed.clamp(p.speed_min, p.speed_max) / speed;
                x *= ratio;
                y *= ratio;
            }
        }

        let vx = (x * ips_factor * p.domain_weights[0]).abs();
        let vy = (y * ips_factor * p.domain_weights[1]).abs();
        let mut speed = if p.lp_norm >= 16.0 || p.lp_norm <= 0.0 {
            vx.max(vy)
        } else if p.lp_norm != 2.0 {
            (vx.powf(p.lp_norm) + vy.powf(p.lp_norm)).powf(1.0 / p.lp_norm)
        } else {
            vx.hypot(vy)
        };
        if let Some(s) = &mut self.input_smoother {
            speed = s.smooth(speed, time);
        }

        let mut weight = p.range_weights[0];
        if directional {
            weight += 2.0 / std::f64::consts::PI * reference_angle * (p.range_weights[1] - p.range_weights[0]);
        }
        let mut scale = 1.0 + (self.curve.eval(speed) - 1.0) * weight;
        if let Some(s) = &mut self.scale_smoother {
            scale = s.smooth(scale, time);
        }
        x *= scale;
        y *= scale;

        if let Some(s) = &mut self.output_smoother {
            let mag = x.hypot(y);
            if mag > 0.0 {
                let sm = s.smooth(mag, time);
                x *= sm / mag;
                y *= sm / mag;
            }
        }

        let adj = p.sensitivity * self.dpi_factor;
        x *= adj;
        y *= adj * p.yx_ratio;
        if p.left_ratio != 1.0 && x < 0.0 {
            x *= p.left_ratio;
        }
        if p.up_ratio != 1.0 && y < 0.0 {
            y *= p.up_ratio;
        }
        [x, y]
    }
}

// ---- tests ------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn args(mode: Mode, gain: bool) -> AccelArgs {
        AccelArgs { mode, gain, ..Default::default() }
    }

    fn sens(a: &AccelArgs, x: f64) -> f64 {
        Curve::new(a).eval(x)
    }

    /// Slope of the output speed x*f(x): the "gain".
    fn gain_at(a: &AccelArgs, x: f64) -> f64 {
        let c = Curve::new(a);
        let h = x * 1e-4;
        ((x + h) * c.eval(x + h) - (x - h) * c.eval(x - h)) / (2.0 * h)
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1.0)
    }

    #[test]
    fn motivity_legacy_limits() {
        let a = args(Mode::Motivity, false);
        assert!(close(sens(&a, 1e-6), 1.0 / 1.5, 1e-3));
        assert!(close(sens(&a, 5.0), 1.0, 1e-12));
        assert!(close(sens(&a, 1e6), 1.5, 1e-3));
    }

    #[test]
    fn motivity_gain_matches_integral() {
        // gain curve = (1/x) * integral_0^x legacy(t) dt
        let legacy = LogLogSigmoid::new(&args(Mode::Motivity, false));
        let a = args(Mode::Motivity, true);
        for x in [0.2, 0.5, 1.0, 2.0, 5.0, 8.0, 12.0, 20.0, 40.0, 100.0, 300.0] {
            let n = 100_000;
            let s: f64 = (0..n).map(|k| legacy.eval((k as f64 + 0.5) * x / n as f64) * x / n as f64).sum();
            assert!(close(sens(&a, x), s / x, 0.01), "x={x}: {} vs {}", sens(&a, x), s / x);
        }
    }

    #[test]
    fn motivity_gain_known_values() {
        // values of Raw Accel 1.6.1 defaults (growth 1, motivity 1.5, midpoint 5)
        let a = args(Mode::Motivity, true);
        assert!(close(sens(&a, 0.1), 0.6667, 1e-3));
        assert!(close(sens(&a, 5.0), 0.7809, 1e-3));
        assert!(close(sens(&a, 10.0), 0.9998, 1e-3));
        assert!(close(sens(&a, 100.0), 1.4407, 1e-3));
    }

    #[test]
    fn synchronous_gain_slope_is_legacy() {
        let leg = args(Mode::Synchronous, false);
        let g = args(Mode::Synchronous, true);
        for x in [1.0, 3.0, 5.0, 10.0, 30.0] {
            assert!(close(gain_at(&g, x), sens(&leg, x), 0.03), "x={x}");
        }
        assert!(close(sens(&leg, 5.0), 1.0, 1e-12));
    }

    #[test]
    fn classic_gain_caps_at_output() {
        let mut a = args(Mode::Classic, true);
        a.acceleration = 0.05;
        // default out cap 1.5: gain must reach exactly 1.5 past the cap and stay continuous
        let c = Curve::new(&a);
        let Curve::ClassicGain { cap, .. } = c.clone() else { panic!() };
        assert!(close(gain_at(&a, cap[0] * 3.0), 1.5, 1e-6));
        let e = 1e-9;
        assert!(close(c.eval(cap[0] - e), c.eval(cap[0] + e), 1e-6));
        assert!(close(gain_at(&a, cap[0] * 0.5), 1.0 + 2.0 * 0.05 * cap[0] * 0.5, 1e-3));
    }

    #[test]
    fn classic_legacy_caps_sensitivity() {
        let mut a = args(Mode::Classic, false);
        a.acceleration = 0.05;
        assert!(close(sens(&a, 1000.0), 1.5, 1e-12));
        assert!(close(sens(&a, 2.0), 1.0 + 0.05 * 2.0, 1e-9));
    }

    #[test]
    fn natural_gain_approaches_limit() {
        let a = args(Mode::Natural, true);
        assert!(close(gain_at(&a, 200.0), 1.5, 1e-3));
        let l = args(Mode::Natural, false);
        assert!(close(sens(&l, 1e4), 1.5, 1e-2));
        assert_eq!(sens(&l, 0.0), 1.0);
    }

    #[test]
    fn power_gain_caps() {
        let a = args(Mode::Power, true);
        let Curve::PowerGain(_, cap, _) = Curve::new(&a) else { panic!() };
        assert!(close(gain_at(&a, cap[0] * 4.0), 1.5, 1e-6));
        let l = args(Mode::Power, false);
        assert!(close(sens(&l, 1e9), 1.5, 1e-12));
        assert!(close(sens(&l, 2.0), 2f64.powf(0.05), 1e-12));
    }

    #[test]
    fn jump_gain_steps() {
        let mut a = args(Mode::Jump, true);
        a.smooth = 0.0;
        assert_eq!(sens(&a, 10.0), 1.0);
        assert!(close(gain_at(&a, 30.0), 1.5, 1e-6));
        let mut s = args(Mode::Jump, true);
        s.smooth = 0.5;
        assert!(close(gain_at(&s, 100.0), 1.5, 1e-3));
        assert!(close(gain_at(&s, 1.0), 1.0, 1e-3));
    }

    #[test]
    fn lookup_interpolates() {
        let mut a = args(Mode::Lookup, false);
        a.lut = vec![[1.0, 1.0], [11.0, 2.0]];
        assert!(close(sens(&a, 6.0), 1.5, 1e-12));
        assert!(close(sens(&a, 1.0), 1.0, 1e-12));
        a.gain = true; // y is output speed
        assert!(close(sens(&a, 11.0), 2.0 / 11.0, 1e-12));
    }

    #[test]
    fn modifier_symmetric_and_rotation() {
        let mut p = Profile::default();
        p.accel = args(Mode::Motivity, true);
        let mut m = Modifier::new(&p);
        let a = m.modify([7.0, -3.0], 1.0);
        let b = m.modify([-7.0, 3.0], 1.0);
        assert!(close(a[0], -b[0], 1e-12) && close(a[1], -b[1], 1e-12));
        p.accel.mode = Mode::Noaccel;
        p.rotation_degrees = 90.0;
        let mut m = Modifier::new(&p);
        let r = m.modify([1.0, 0.0], 1.0);
        assert!(r[0].abs() < 1e-12 && close(r[1], 1.0, 1e-12));
    }

    #[test]
    fn noaccel_passthrough_with_sens() {
        let mut p = Profile::default();
        p.sensitivity = 0.5;
        p.yx_ratio = 2.0;
        let mut m = Modifier::new(&p);
        assert_eq!(m.modify([4.0, 4.0], 1.0), [2.0, 4.0]);
    }

    #[test]
    fn every_default_mode_is_finite() {
        for mode in Mode::ALL {
            for gain in [false, true] {
                let a = args(mode, gain);
                for x in [0.0, 1e-3, 0.5, 1.0, 5.0, 50.0, 500.0, 5000.0] {
                    let v = sens(&a, x);
                    assert!(v.is_finite(), "{mode:?} gain={gain} x={x} -> {v}");
                }
            }
        }
    }
}
