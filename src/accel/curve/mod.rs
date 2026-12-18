//! The curves, each a function from speed to sensitivity built from the
//! settings, with Raw Accel's shapes.
//!
//! Each curve gives one formula, which is the sensitivity or, in gain mode,
//! the gain; [`GainTable`] turns a gain into sensitivity. Caps limit that
//! formula directly.

mod classic;
mod gain;
mod jump;
mod lookup;
mod natural;
mod power;
mod synchronous;

use crate::accel::{AccelArgs, Mode};
use gain::GainTable;

/// Sensitivity as a function of speed.
pub struct Curve(Box<dyn Fn(f64) -> f64 + Send + Sync>);

impl std::fmt::Debug for Curve {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Curve")
    }
}

/// Raw Accel 1.5's Motivity sigmoid, exp(ln(m) · tanh(e^g · ln(x/mid) / 2)),
/// is exactly Synchronous with a smoothness of 0.5, the sync speed at the
/// midpoint and gamma = ln(m) · e^g / 2.
fn motivity_as_synchronous(args: &AccelArgs) -> AccelArgs {
    AccelArgs {
        mode: Mode::Synchronous,
        gamma: args.motivity.ln() * args.growth_rate.exp() / 2.0,
        sync_speed: args.midpoint,
        smooth: 0.5,
        ..args.clone()
    }
}

impl Curve {
    pub fn new(args: &AccelArgs) -> Self {
        match args.mode {
            Mode::NoAccel => Curve::from_sensitivity(|_| 1.0),
            Mode::Classic => Curve::from_shape(args, classic::shape(args)),
            Mode::Natural => Curve::from_shape(args, natural::shape(args)),
            Mode::Power => Curve::from_shape(args, power::shape(args)),
            Mode::Synchronous => Curve::from_shape(args, synchronous::shape(args)),
            Mode::Motivity => Curve::new(&motivity_as_synchronous(args)),
            // A table would round off the corner.
            Mode::Jump if args.gain && jump::is_step(args) => Curve::from_sensitivity(jump::step_sensitivity(args)),
            Mode::Jump => Curve::from_shape(args, jump::shape(args)),
            // In gain mode its points give the output speed, not the gain.
            Mode::Lookup => Curve::from_sensitivity(lookup::sensitivity(args)),
        }
    }

    fn from_sensitivity(sensitivity: impl Fn(f64) -> f64 + Send + Sync + 'static) -> Self {
        Curve(Box::new(sensitivity))
    }

    /// From a curve's formula: the sensitivity, or in gain mode the gain.
    fn from_shape(args: &AccelArgs, shape: impl Fn(f64) -> f64 + Send + Sync + 'static) -> Self {
        if args.gain {
            let table = GainTable::new(shape);
            Curve::from_sensitivity(move |x| table.sensitivity(x))
        } else {
            Curve::from_sensitivity(shape)
        }
    }

    pub fn sensitivity(&self, speed: f64) -> f64 {
        (self.0)(speed)
    }

    pub fn weighted_sensitivity(&self, speed: f64, range_weight: f64) -> f64 {
        1.0 + (self.sensitivity(speed) - 1.0) * range_weight
    }
}
