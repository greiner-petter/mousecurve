use super::Cap;
use crate::accel::{AccelArgs, CapMode, Vec2};

fn acceleration_through_point(x: f64, y: f64, args: &AccelArgs) -> f64 {
    let power = args.exponent_classic;
    (x * y * (x - args.input_offset).powf(-power)).powf(1.0 / (power - 1.0))
}

fn gain_at(x: f64, accel: f64, power: f64, offset: f64) -> f64 {
    power * (accel * (x - offset)).powf(power - 1.0)
}

fn gain_inverse(y: f64, accel: f64, power: f64, offset: f64) -> f64 {
    (accel * offset + (y / power).powf(1.0 / (power - 1.0))) / accel
}

fn acceleration_through_gain_point(x: f64, y: f64, power: f64, offset: f64) -> f64 {
    -(y / power).powf(1.0 / (power - 1.0)) / (offset - x)
}

fn signed(value: f64) -> (f64, f64) {
    if value < 0.0 { (-value, -1.0) } else { (value, 1.0) }
}

pub fn curve(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (offset, power, acceleration) = (args.input_offset, args.exponent_classic, args.acceleration);
    let shape = move |acceleration: f64| {
        let raised = acceleration.powf(power - 1.0);
        move |x: f64| raised * (x - offset).powf(power) / x
    };
    let (base, cap, sign) = match (args.gain, args.cap_mode) {
        (true, CapMode::InputOutput) => {
            let (cap_y, sign) = signed(args.cap.y - 1.0);
            let at = Vec2::new(args.cap.x, cap_y);
            let base = shape(acceleration_through_gain_point(at.x, at.y, power, offset));
            (base, Cap::gain(base, at), sign)
        }
        (true, CapMode::Input) => {
            let base = shape(acceleration);
            let cap = if args.cap.x > 0.0 {
                Cap::gain(base, Vec2::new(args.cap.x, gain_at(args.cap.x, acceleration, power, offset)))
            } else {
                Cap::NO_GAIN_CAP
            };
            (base, cap, 1.0)
        }
        (true, CapMode::Output) => {
            let base = shape(acceleration);
            if args.cap.y <= 0.0 {
                (base, Cap::NO_GAIN_CAP, 1.0)
            } else if args.cap.y - 1.0 == 0.0 {
                (base, Cap::Gain { at: Vec2::ZERO, constant: 0.0 }, 1.0)
            } else {
                let (cap_y, sign) = signed(args.cap.y - 1.0);
                (base, Cap::gain(base, Vec2::new(gain_inverse(cap_y, acceleration, power, offset), cap_y)), sign)
            }
        }
        (false, CapMode::InputOutput) => {
            let (cap, sign) = signed(args.cap.y - 1.0);
            (shape(acceleration_through_point(args.cap.x, cap, args)), Cap::Sensitivity(cap), sign)
        }
        (false, CapMode::Input) => {
            let base = shape(acceleration);
            (base, Cap::Sensitivity(if args.cap.x > 0.0 { base(args.cap.x) } else { f64::MAX }), 1.0)
        }
        (false, CapMode::Output) => {
            let (cap, sign) = if args.cap.y > 0.0 { signed(args.cap.y - 1.0) } else { (f64::MAX, 1.0) };
            (shape(acceleration), Cap::Sensitivity(cap), sign)
        }
    };
    move |x| if x <= offset { 1.0 } else { sign * cap.apply(x, base) + 1.0 }
}
