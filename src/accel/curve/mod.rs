mod classic;
mod jump;
mod lookup;
mod natural;
mod power;
mod synchronous;

use crate::accel::{AccelArgs, Mode};
use classic::{ClassicGain, ClassicLegacy};
use jump::{JumpGain, JumpLegacy};
use lookup::Lookup;
use natural::{NaturalGain, NaturalLegacy};
use power::{PowerGain, PowerLegacy};
use std::sync::Arc;
use synchronous::{SynchronousGain, SynchronousLegacy};

/// Sensitivity as a function of speed.
#[derive(Clone)]
pub struct Curve(Arc<dyn Fn(f64) -> f64 + Send + Sync>);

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
        macro_rules! curve {
            ($kind:ident) => {{
                let curve = $kind::new(args);
                Curve(Arc::new(move |speed| curve.sensitivity(speed)))
            }};
        }
        match (args.mode, args.gain) {
            (Mode::NoAccel, _) => Curve(Arc::new(|_| 1.0)),
            (Mode::Classic, true) => curve!(ClassicGain),
            (Mode::Classic, false) => curve!(ClassicLegacy),
            (Mode::Jump, true) => curve!(JumpGain),
            (Mode::Jump, false) => curve!(JumpLegacy),
            (Mode::Natural, true) => curve!(NaturalGain),
            (Mode::Natural, false) => curve!(NaturalLegacy),
            (Mode::Power, true) => curve!(PowerGain),
            (Mode::Power, false) => curve!(PowerLegacy),
            (Mode::Synchronous, true) => curve!(SynchronousGain),
            (Mode::Synchronous, false) => curve!(SynchronousLegacy),
            (Mode::Motivity, _) => Curve::new(&motivity_as_synchronous(args)),
            (Mode::Lookup, _) => curve!(Lookup),
        }
    }

    pub fn sensitivity(&self, speed: f64) -> f64 {
        (self.0)(speed)
    }

    pub fn weighted_sensitivity(&self, speed: f64, range_weight: f64) -> f64 {
        1.0 + (self.sensitivity(speed) - 1.0) * range_weight
    }
}
