use crate::accel::{NORMALIZED_DPI, Vec2};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Classic,
    Jump,
    Natural,
    Synchronous,
    /// Raw Accel 1.5's Motivity curve, which Synchronous replaced.
    Motivity,
    Power,
    Lookup,
    #[default]
    NoAccel,
}

impl Mode {
    pub const ALL: [Mode; 8] =
        [Mode::NoAccel, Mode::Classic, Mode::Jump, Mode::Natural, Mode::Synchronous, Mode::Motivity, Mode::Power, Mode::Lookup];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Classic => "Classic",
            Mode::Jump => "Jump",
            Mode::Natural => "Natural",
            Mode::Synchronous => "Synchronous",
            Mode::Motivity => "Motivity",
            Mode::Power => "Power",
            Mode::Lookup => "Lookup table",
            Mode::NoAccel => "No acceleration",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapMode {
    InputOutput,
    Input,
    #[default]
    Output,
}

impl CapMode {
    pub const ALL: [CapMode; 3] = [CapMode::Output, CapMode::Input, CapMode::InputOutput];

    pub fn label(self) -> &'static str {
        match self {
            CapMode::InputOutput => "Input and output",
            CapMode::Input => "Input",
            CapMode::Output => "Output",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl fmt::Display for Axis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Axis::X => "horizontal curve",
            Axis::Y => "vertical curve",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccelArgs {
    pub mode: Mode,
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
    pub growth_rate: f64,
    pub midpoint: f64,
    pub smooth: f64,
    pub cap: Vec2,
    pub cap_mode: CapMode,
    pub lookup_points: Vec<[f64; 2]>,
}

impl Default for AccelArgs {
    fn default() -> Self {
        Self {
            mode: Mode::NoAccel,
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
            growth_rate: 1.0,
            midpoint: 5.0,
            smooth: 0.5,
            cap: Vec2::new(15.0, 1.5),
            cap_mode: CapMode::Output,
            lookup_points: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeedArgs {
    pub whole: bool,
    pub lp_norm: f64,
    pub input_smooth_halflife: f64,
    pub scale_smooth_halflife: f64,
    pub output_smooth_halflife: f64,
}

impl Default for SpeedArgs {
    fn default() -> Self {
        Self {
            whole: true,
            lp_norm: 2.0,
            input_smooth_halflife: 0.0,
            scale_smooth_halflife: 0.0,
            output_smooth_halflife: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Comes from the profile's file name, so it is not stored inside the file.
    #[serde(skip)]
    pub name: String,
    pub domain_weights: Vec2,
    pub range_weights: Vec2,
    pub accel_x: AccelArgs,
    pub accel_y: AccelArgs,
    pub speed: SpeedArgs,
    pub output_dpi: f64,
    pub yx_ratio: f64,
    pub lr_ratio: f64,
    pub ud_ratio: f64,
    pub rotation_degrees: f64,
    pub snap_degrees: f64,
    pub speed_min: f64,
    pub speed_max: f64,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Default".into(),
            domain_weights: Vec2::splat(1.0),
            range_weights: Vec2::splat(1.0),
            accel_x: AccelArgs::default(),
            accel_y: AccelArgs::default(),
            speed: SpeedArgs::default(),
            output_dpi: NORMALIZED_DPI,
            yx_ratio: 1.0,
            lr_ratio: 1.0,
            ud_ratio: 1.0,
            rotation_degrees: 0.0,
            snap_degrees: 0.0,
            speed_min: 0.0,
            speed_max: 0.0,
        }
    }
}

impl Profile {
    pub fn args(&self, axis: Axis) -> &AccelArgs {
        match axis {
            Axis::X => &self.accel_x,
            Axis::Y => &self.accel_y,
        }
    }

    pub fn args_mut(&mut self, axis: Axis) -> &mut AccelArgs {
        match axis {
            Axis::X => &mut self.accel_x,
            Axis::Y => &mut self.accel_y,
        }
    }

    pub fn curve_axes(&self) -> &'static [Axis] {
        if self.speed.whole { &[Axis::X] } else { &[Axis::X, Axis::Y] }
    }
}
