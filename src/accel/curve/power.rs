use super::Cap;
use crate::accel::{AccelArgs, CapMode, Vec2};

fn gain_at(input: f64, power: f64, scale: f64) -> f64 {
    (power + 1.0) * (input * scale).powf(power)
}

fn gain_inverse(gain: f64, power: f64, scale: f64) -> f64 {
    (gain / (power + 1.0)).powf(1.0 / power) / scale
}

fn scale_through_gain_point(input: f64, gain: f64, power: f64) -> f64 {
    (gain / (power + 1.0)).powf(1.0 / power) / input
}

fn scale_through_output_point(input: f64, output: f64, power: f64, constant: f64) -> f64 {
    (output - constant / input).powf(1.0 / power) / input
}

pub fn curve(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (exponent, cap) = (args.exponent_power, args.cap);
    let through_point = args.cap_mode == CapMode::InputOutput;
    let scale = match (through_point, args.gain) {
        (true, true) => scale_through_gain_point(cap.x, cap.y, exponent),
        (true, false) => scale_through_output_point(cap.x, cap.y, exponent, 0.0),
        (false, _) => args.scale,
    };
    // Below the offset the sensitivity stays at the output offset.
    let offset = if through_point && !args.gain {
        Vec2::ZERO
    } else {
        Vec2::new(gain_inverse(args.output_offset, exponent, scale), args.output_offset)
    };
    let constant = offset.x * offset.y * exponent / (exponent + 1.0);
    let base = move |x: f64| if x <= offset.x { offset.y } else { (scale * x).powf(exponent) + constant / x };
    let cap = match (args.gain, args.cap_mode) {
        (true, CapMode::InputOutput) => Cap::gain(base, cap),
        (true, CapMode::Input) if cap.x > 0.0 && cap.x <= offset.x => {
            Cap::Gain { at: Vec2::new(0.0, offset.y), constant: 0.0 }
        }
        (true, CapMode::Input) if cap.x > 0.0 => Cap::gain(base, Vec2::new(cap.x, gain_at(cap.x, exponent, scale))),
        (true, CapMode::Output) if cap.y > 0.0 => {
            Cap::gain(base, Vec2::new(gain_inverse(cap.y, exponent, scale), cap.y))
        }
        (true, _) => Cap::NO_GAIN_CAP,
        (false, CapMode::InputOutput) => Cap::Sensitivity(cap.y),
        (false, CapMode::Input) if cap.x > 0.0 => Cap::Sensitivity(base(cap.x)),
        (false, CapMode::Output) if cap.y > 0.0 => Cap::Sensitivity(cap.y),
        (false, _) => Cap::Sensitivity(f64::MAX),
    };
    move |x| cap.apply(x, base)
}
