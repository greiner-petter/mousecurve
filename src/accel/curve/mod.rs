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
use synchronous::{SynchronousGain, SynchronousLegacy};

#[derive(Clone, Debug)]
pub enum Curve {
    NoAccel,
    ClassicGain(ClassicGain),
    ClassicLegacy(ClassicLegacy),
    JumpGain(JumpGain),
    JumpLegacy(JumpLegacy),
    NaturalGain(NaturalGain),
    NaturalLegacy(NaturalLegacy),
    PowerGain(PowerGain),
    PowerLegacy(PowerLegacy),
    SynchronousGain(SynchronousGain),
    SynchronousLegacy(SynchronousLegacy),
    Lookup(Lookup),
}

impl Curve {
    pub fn new(args: &AccelArgs) -> Self {
        match (args.mode, args.gain) {
            (Mode::NoAccel, _) => Curve::NoAccel,
            (Mode::Classic, true) => Curve::ClassicGain(ClassicGain::new(args)),
            (Mode::Classic, false) => Curve::ClassicLegacy(ClassicLegacy::new(args)),
            (Mode::Jump, true) => Curve::JumpGain(JumpGain::new(args)),
            (Mode::Jump, false) => Curve::JumpLegacy(JumpLegacy::new(args)),
            (Mode::Natural, true) => Curve::NaturalGain(NaturalGain::new(args)),
            (Mode::Natural, false) => Curve::NaturalLegacy(NaturalLegacy::new(args)),
            (Mode::Power, true) => Curve::PowerGain(PowerGain::new(args)),
            (Mode::Power, false) => Curve::PowerLegacy(PowerLegacy::new(args)),
            (Mode::Synchronous, true) => Curve::SynchronousGain(SynchronousGain::new(args)),
            (Mode::Synchronous, false) => Curve::SynchronousLegacy(SynchronousLegacy::new(args)),
            (Mode::Lookup, _) => Curve::Lookup(Lookup::new(args)),
        }
    }

    pub fn sensitivity(&self, speed: f64) -> f64 {
        match self {
            Curve::NoAccel => 1.0,
            Curve::ClassicGain(c) => c.sensitivity(speed),
            Curve::ClassicLegacy(c) => c.sensitivity(speed),
            Curve::JumpGain(c) => c.sensitivity(speed),
            Curve::JumpLegacy(c) => c.sensitivity(speed),
            Curve::NaturalGain(c) => c.sensitivity(speed),
            Curve::NaturalLegacy(c) => c.sensitivity(speed),
            Curve::PowerGain(c) => c.sensitivity(speed),
            Curve::PowerLegacy(c) => c.sensitivity(speed),
            Curve::SynchronousGain(c) => c.sensitivity(speed),
            Curve::SynchronousLegacy(c) => c.sensitivity(speed),
            Curve::Lookup(c) => c.sensitivity(speed),
        }
    }

    pub fn weighted_sensitivity(&self, speed: f64, range_weight: f64) -> f64 {
        1.0 + (self.sensitivity(speed) - 1.0) * range_weight
    }
}
