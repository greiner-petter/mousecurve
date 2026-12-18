use crate::accel::{AccelArgs, CapMode};

pub fn shape(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (exponent, gain, cap) = (args.exponent_power, args.gain, args.cap);
    let through_point = args.cap_mode == CapMode::InputOutput;
    let scale = match (through_point, gain) {
        (true, true) => (cap.y / (exponent + 1.0)).powf(exponent.recip()) / cap.x,
        (true, false) => cap.y.powf(exponent.recip()) / cap.x,
        (false, _) => args.scale,
    };
    let floor = if through_point && !gain { 0.0 } else { args.output_offset };
    let reach = (floor / (exponent + 1.0)).powf(exponent.recip()) / scale;
    let constant = reach * floor * exponent / (exponent + 1.0);
    let value = move |x: f64| {
        if gain {
            ((exponent + 1.0) * (scale * x).powf(exponent)).max(floor)
        } else if x <= reach {
            floor
        } else {
            (scale * x).powf(exponent) + constant / x
        }
    };
    let limit = match args.cap_mode {
        CapMode::InputOutput => cap.y,
        CapMode::Input if cap.x > 0.0 => value(cap.x),
        CapMode::Output if cap.y > 0.0 => cap.y,
        _ => f64::INFINITY,
    };
    move |x| value(x).min(limit)
}
