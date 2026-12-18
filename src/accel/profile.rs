//! The settings that describe a curve and how motion feeds into it.

use crate::accel::{NORMALIZED_DPI, Vec2};
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;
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

/// Which of a curve's settings fix where its cap sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapMode {
    /// The curve passes through the cap point, and its steepness follows.
    InputOutput,
    /// The curve stops rising at the cap speed.
    Input,
    /// The curve stops rising at the cap sensitivity.
    #[default]
    Output,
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

/// One curve's settings. Each mode reads only some of them.
#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct AccelArgs {
    pub mode: Mode,
    /// The settings shape the gain (how fast the output speed rises) rather
    /// than the sensitivity.
    #[default(true)]
    pub gain: bool,
    pub input_offset: f64,
    pub output_offset: f64,
    #[default(0.005)]
    pub acceleration: f64,
    #[default(0.1)]
    pub decay_rate: f64,
    #[default(1.0)]
    pub gamma: f64,
    #[default(1.5)]
    pub motivity: f64,
    #[default(2.0)]
    pub exponent_classic: f64,
    #[default(1.0)]
    pub scale: f64,
    #[default(0.05)]
    pub exponent_power: f64,
    #[default(1.5)]
    pub limit: f64,
    #[default(5.0)]
    pub sync_speed: f64,
    #[default(1.0)]
    pub growth_rate: f64,
    #[default(5.0)]
    pub midpoint: f64,
    #[default(0.5)]
    pub smooth: f64,
    /// Input speed and output sensitivity (or gain); which count depends on
    /// `cap_mode`.
    #[default(Vec2::new(15.0, 1.5))]
    pub cap: Vec2,
    pub cap_mode: CapMode,
    /// `[speed, sensitivity]` pairs, or `[speed, output speed]` with `gain`.
    pub lookup_points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeedArgs {
    /// One curve for the combined speed, rather than one per axis.
    #[default(true)]
    pub whole: bool,
    /// The p of the Lp norm that combines the axes: 2 is the usual length,
    /// large values approach the larger of the two.
    #[default(2.0)]
    pub lp_norm: f64,
    pub input_smooth_halflife: f64,
    pub scale_smooth_halflife: f64,
    pub output_smooth_halflife: f64,
}

#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// How much each axis counts toward the speed.
    #[default(Vec2::ONE)]
    pub domain_weights: Vec2,
    /// How much of the curve's effect each axis gets.
    #[default(Vec2::ONE)]
    pub range_weights: Vec2,
    pub accel_x: AccelArgs,
    pub accel_y: AccelArgs,
    pub speed: SpeedArgs,
    #[default(NORMALIZED_DPI)]
    pub output_dpi: f64,
    #[default(1.0)]
    pub yx_ratio: f64,
    #[default(1.0)]
    pub lr_ratio: f64,
    #[default(1.0)]
    pub ud_ratio: f64,
    pub rotation_degrees: f64,
    pub snap_degrees: f64,
    pub speed_min: f64,
    /// 0 turns the speed limits off.
    pub speed_max: f64,
}

impl Profile {
    pub fn args(&self, axis: Axis) -> &AccelArgs {
        match axis {
            Axis::X => &self.accel_x,
            Axis::Y => &self.accel_y,
        }
    }

    /// The curves in use: one for the combined speed, or one per axis.
    pub fn curve_axes(&self) -> &'static [Axis] {
        if self.speed.whole { &[Axis::X] } else { &[Axis::X, Axis::Y] }
    }
}
