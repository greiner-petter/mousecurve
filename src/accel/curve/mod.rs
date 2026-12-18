//! The curves, each a function from speed to sensitivity built from the
//! settings, with Raw Accel's formulas.

mod classic;
mod jump;
mod lookup;
mod natural;
mod power;
mod synchronous;

use crate::accel::{AccelArgs, Mode, Vec2};
use std::sync::Arc;

/// Sensitivity as a function of speed.
#[derive(Clone)]
pub struct Curve(Arc<dyn Fn(f64) -> f64 + Send + Sync>);

impl std::fmt::Debug for Curve {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Curve")
    }
}

/// Where a curve stops rising.
#[derive(Clone, Copy, Debug)]
enum Cap {
    /// The sensitivity goes no higher.
    Sensitivity(f64),
    /// Gain mode: past `at.x` the gain stays `at.y`, carrying on from the
    /// output speed the curve had there.
    Gain { at: Vec2, constant: f64 },
}

impl Cap {
    const NO_GAIN_CAP: Cap = Cap::Gain { at: Vec2::splat(f64::MAX), constant: 0.0 };

    fn gain(base: impl Fn(f64) -> f64, at: Vec2) -> Self {
        Cap::Gain { at, constant: (base(at.x) - at.y) * at.x }
    }

    fn apply(self, x: f64, base: impl Fn(f64) -> f64) -> f64 {
        match self {
            Cap::Sensitivity(cap) => base(x).min(cap),
            Cap::Gain { at, constant } => {
                if x < at.x {
                    base(x)
                } else {
                    at.y + constant / x
                }
            }
        }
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
        Curve(match args.mode {
            Mode::NoAccel => Arc::new(|_| 1.0),
            Mode::Classic => Arc::new(classic::curve(args)),
            Mode::Jump => Arc::new(jump::curve(args)),
            Mode::Natural => Arc::new(natural::curve(args)),
            Mode::Power => Arc::new(power::curve(args)),
            Mode::Synchronous if args.gain => Arc::new(synchronous::gain(args)),
            Mode::Synchronous => Arc::new(synchronous::legacy(args)),
            Mode::Motivity => return Curve::new(&motivity_as_synchronous(args)),
            Mode::Lookup => Arc::new(lookup::curve(args)),
        })
    }

    pub fn sensitivity(&self, speed: f64) -> f64 {
        (self.0)(speed)
    }

    pub fn weighted_sensitivity(&self, speed: f64, range_weight: f64) -> f64 {
        1.0 + (self.sensitivity(speed) - 1.0) * range_weight
    }
}
