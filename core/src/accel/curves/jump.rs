use crate::accel::AccelArgs;
use std::f64::consts::TAU;

fn width(args: &AccelArgs) -> f64 {
    (args.smooth * args.cap.x / TAU).max(f64::MIN_POSITIVE)
}

pub fn sensitivity(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (at, rise, width) = (args.cap.x, args.cap.y - 1.0, width(args));
    move |x| 1.0 + rise / (1.0 + ((at - x) / width).exp())
}

pub fn gain_sensitivity(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (at, rise, width) = (args.cap.x, args.cap.y - 1.0, width(args));
    let gain = sensitivity(args);
    let integral = move |x: f64| (x - at).max(0.0) + width * (-(x - at).abs() / width).exp().ln_1p();
    move |x| if x <= 0.0 { gain(0.0) } else { 1.0 + rise * (integral(x) - integral(0.0)) / x }
}
