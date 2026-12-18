use crate::accel::{AccelArgs, Vec2};
use std::f64::consts::TAU;

pub fn curve(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let at = Vec2::new(args.cap.x, args.cap.y - 1.0);
    let rate_inverse = args.smooth * at.x;
    let rate = if rate_inverse < 1.0 { 0.0 } else { TAU / rate_inverse };
    let smooth = rate != 0.0;
    let decay = move |x: f64| (rate * (at.x - x)).exp();
    let antiderivative = move |x: f64| at.y * (x + (1.0 + decay(x)).ln() / rate);
    let constant = if smooth { -antiderivative(0.0) } else { 0.0 };
    let gain = args.gain;
    move |x| match (gain, smooth) {
        (true, _) if x <= 0.0 => 1.0,
        (true, true) => 1.0 + (antiderivative(x) + constant) / x,
        (false, true) => at.y / (1.0 + decay(x)) + 1.0,
        _ if x < at.x => 1.0,
        (true, false) => 1.0 + at.y * (x - at.x) / x,
        (false, false) => 1.0 + at.y,
    }
}
