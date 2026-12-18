use crate::accel::{AccelArgs, CapMode};

/// Rises as a power of the speed past the offset. A cap below 1 turns the
/// curve downward.
pub fn shape(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (offset, power, gain, cap) = (args.input_offset, args.exponent_classic, args.gain, args.cap);
    // How far the sensitivity (or gain) rises above 1.
    let rise = move |acceleration: f64, x: f64| {
        let past = x - offset;
        if past <= 0.0 {
            0.0
        } else if gain {
            power * (acceleration * past).powf(power - 1.0)
        } else {
            acceleration.powf(power - 1.0) * past.powf(power) / x
        }
    };
    let (target, sign) = ((cap.y - 1.0).abs(), (cap.y - 1.0).signum());
    let (acceleration, limit, sign) = match args.cap_mode {
        // Steep enough to pass through the cap point.
        CapMode::InputOutput => {
            let past = cap.x - offset;
            let acceleration = if gain {
                (target / power).powf((power - 1.0).recip()) / past
            } else {
                (cap.x * target / past.powf(power)).powf((power - 1.0).recip())
            };
            (acceleration, target, sign)
        }
        CapMode::Input if cap.x > 0.0 => (args.acceleration, rise(args.acceleration, cap.x), 1.0),
        CapMode::Output if cap.y > 0.0 => (args.acceleration, target, sign),
        _ => (args.acceleration, f64::INFINITY, 1.0),
    };
    move |x| 1.0 + sign * rise(acceleration, x).min(limit)
}
