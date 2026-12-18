use crate::accel::AccelArgs;
use std::f64::consts::TAU;

fn rate(args: &AccelArgs) -> Option<f64> {
    let width = args.smooth * args.cap.x;
    (width >= 1.0).then(|| TAU / width)
}

pub fn is_step(args: &AccelArgs) -> bool {
    rate(args).is_none()
}

pub fn shape(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (at, rise, rate) = (args.cap.x, args.cap.y - 1.0, rate(args));
    move |x| {
        let progress = match rate {
            Some(rate) => (1.0 + (rate * (at - x)).exp()).recip(),
            None if x < at => 0.0,
            None => 1.0,
        };
        1.0 + rise * progress
    }
}

pub fn step_sensitivity(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (at, rise) = (args.cap.x, args.cap.y - 1.0);
    move |x| if x <= at { 1.0 } else { 1.0 + rise * (x - at) / x }
}
