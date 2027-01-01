mod classic;
mod gain;
mod jump;
mod lookup;
mod natural;
mod power;
mod synchronous;

use crate::accel::{AccelArgs, Axis, Mode, Profile};
use gain::GainTable;

const DERIVATIVE_STEP: f64 = 1e-3;

pub struct Curve(Box<dyn Fn(f64) -> f64 + Send + Sync>);

/// Raw Accel 1.5's Motivity sigmoid equals Synchronous with these settings.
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
            Mode::Jump if args.gain => Curve::from_sensitivity(jump::gain_sensitivity(args)),
            Mode::Jump => Curve::from_sensitivity(jump::sensitivity(args)),
            Mode::Lookup => Curve::from_sensitivity(lookup::sensitivity(args)),
        }
    }

    fn from_sensitivity(sensitivity: impl Fn(f64) -> f64 + Send + Sync + 'static) -> Self {
        Curve(Box::new(sensitivity))
    }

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    pub input_speed: f64,
    pub sensitivity: f64,
    pub output_speed: f64,
    pub gain: f64,
}

pub fn sample_curve(profile: &Profile, axis: Axis, speeds: impl IntoIterator<Item = f64>) -> Vec<CurvePoint> {
    let curve = Curve::new(profile.args(axis));
    let (range_weight, axis_ratio) = match axis {
        Axis::X => (profile.range_weights.x, 1.0),
        Axis::Y => (profile.range_weights.y, profile.yx_ratio),
    };
    let output_factor = profile.sensitivity * axis_ratio;
    let highest = if profile.speed_max > 0.0 { profile.speed_max } else { f64::INFINITY };
    let limited = |speed: f64| speed.max(profile.speed_min).min(highest);
    let output_speed =
        |speed: f64| curve.weighted_sensitivity(limited(speed), range_weight) * output_factor * limited(speed);
    let sensitivity = |speed: f64| {
        if limited(speed) == speed {
            curve.weighted_sensitivity(speed, range_weight) * output_factor
        } else {
            output_speed(speed) / speed
        }
    };
    speeds
        .into_iter()
        .map(|speed| {
            let low = (speed - DERIVATIVE_STEP).max(0.0);
            let high = speed + DERIVATIVE_STEP;
            CurvePoint {
                input_speed: speed,
                sensitivity: sensitivity(speed),
                output_speed: output_speed(speed),
                gain: (output_speed(high) - output_speed(low)) / (high - low),
            }
        })
        .collect()
}
