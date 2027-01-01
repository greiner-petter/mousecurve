use crate::accel::Vec2;
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CapMode {
    #[serde(rename = "both")]
    InputOutput,
    #[serde(rename = "speed")]
    Input,
    #[default]
    #[serde(rename = "sensitivity")]
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    #[serde(rename = "horizontal")]
    X,
    #[serde(rename = "vertical")]
    Y,
}

impl Axis {
    pub fn table(self) -> &'static str {
        match self {
            Axis::X => "horizontal",
            Axis::Y => "vertical",
        }
    }
}

#[derive(Clone, Debug, PartialEq, SmartDefault)]
pub struct AccelArgs {
    pub mode: Mode,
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
    #[default(Vec2::new(15.0, 1.5))]
    pub cap: Vec2,
    pub cap_mode: CapMode,
    pub lookup_points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, SmartDefault)]
pub struct SpeedArgs {
    #[default(true)]
    pub whole: bool,
    #[default(2.0)]
    pub lp_norm: f64,
    pub input_smooth_halflife: f64,
    pub scale_smooth_halflife: f64,
    pub output_smooth_halflife: f64,
}

#[derive(Clone, Debug, PartialEq, SmartDefault)]
pub struct Profile {
    #[default(Vec2::ONE)]
    pub domain_weights: Vec2,
    #[default(Vec2::ONE)]
    pub range_weights: Vec2,
    /// The curve of both directions while they are linked.
    pub accel_x: AccelArgs,
    pub accel_y: AccelArgs,
    /// Whose curve the linked one is; `accel_y` then keeps the curve of the other direction.
    /// None while they are separate, and if they never were.
    pub linked_from: Option<Axis>,
    pub speed: SpeedArgs,
    #[default(1.0)]
    pub sensitivity: f64,
    #[default(1.0)]
    pub yx_ratio: f64,
    #[default(1.0)]
    pub lr_ratio: f64,
    #[default(1.0)]
    pub ud_ratio: f64,
    pub rotation_degrees: f64,
    pub snap_degrees: f64,
    pub speed_min: f64,
    pub speed_max: f64,
}

impl Profile {
    pub(crate) fn args(&self, axis: Axis) -> &AccelArgs {
        match axis {
            Axis::X => &self.accel_x,
            Axis::Y => &self.accel_y,
        }
    }

    pub fn link(&mut self, from: Axis) {
        if self.speed.whole {
            return;
        }
        if from == Axis::Y {
            std::mem::swap(&mut self.accel_x, &mut self.accel_y);
        }
        self.linked_from = Some(from);
        self.speed.whole = true;
    }

    pub fn unlink(&mut self) {
        if !self.speed.whole {
            return;
        }
        match self.linked_from.take() {
            Some(Axis::X) => {}
            Some(Axis::Y) => std::mem::swap(&mut self.accel_x, &mut self.accel_y),
            None => self.accel_y = self.accel_x.clone(),
        }
        self.speed.whole = false;
    }

    pub fn has_curve(&self) -> bool {
        self.curve_axes().iter().any(|&axis| self.args(axis).mode != Mode::NoAccel)
    }

    pub fn curve_axes(&self) -> &'static [Axis] {
        if self.speed.whole { &[Axis::X] } else { &[Axis::X, Axis::Y] }
    }
}
