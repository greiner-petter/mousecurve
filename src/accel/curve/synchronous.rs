use crate::accel::AccelArgs;
use libm::{ilogb, scalbn};

const SHARPNESS_FOR_LINEAR_CLAMP: f64 = 16.0;

pub fn legacy(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + Copy + use<> {
    let (sync_speed, log_sync_speed) = (args.sync_speed, args.sync_speed.ln());
    let (minimum, maximum, log_motivity) = (1.0 / args.motivity, args.motivity, args.motivity.ln());
    let gamma_constant = args.gamma / log_motivity;
    let sharpness = if args.smooth == 0.0 { SHARPNESS_FOR_LINEAR_CLAMP } else { 0.5 / args.smooth };
    let linear_clamp = sharpness >= SHARPNESS_FOR_LINEAR_CLAMP;
    move |x: f64| {
        if linear_clamp {
            let log_space = gamma_constant * (x.ln() - log_sync_speed);
            return if log_space < -1.0 {
                minimum
            } else if log_space > 1.0 {
                maximum
            } else {
                (log_space * log_motivity).exp()
            };
        }
        if x == sync_speed {
            return 1.0;
        }
        let log_difference = x.ln() - log_sync_speed;
        let log_space = gamma_constant * log_difference.abs();
        let magnitude = log_space.powf(sharpness).tanh().powf(1.0 / sharpness);
        let exponent = if log_difference > 0.0 { magnitude } else { -magnitude };
        (exponent * log_motivity).exp()
    }
}

/// The table's speeds: 16 points per doubling (Raw Accel uses 8), from 2^-3
/// to 2^9.
const START: i32 = -3;
const STOP: i32 = 9;
const STEPS: i32 = 16;

fn table_speeds() -> impl Iterator<Item = f64> {
    (START..STOP)
        .flat_map(|e| {
            let scale = scalbn(1.0, e) / f64::from(STEPS);
            (0..STEPS).map(move |i| f64::from(i + STEPS) * scale)
        })
        .chain(std::iter::once(scalbn(1.0, STOP)))
}

/// Gain mode needs the integral of the sensitivity (the output speed).
/// Like Raw Accel, it is precomputed at points spaced evenly per doubling of
/// speed. Between points Raw Accel interpolates linearly, which makes the gain
/// (the slope) jump at every point. Here each point also keeps the exact
/// slope, and cubic Hermite interpolation uses it, so the gain is continuous.
pub fn gain(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let curve = legacy(args);
    let sensitivity = move |x: f64| curve(x.max(f64::MIN_POSITIVE));
    let speeds: Vec<f64> = table_speeds().collect();
    let slopes: Vec<f64> = speeds.iter().map(|&x| sensitivity(x)).collect();
    let mut integral = 0.0;
    let mut previous = 0.0;
    let velocities: Vec<f64> = speeds
        .iter()
        .map(|&x| {
            // Simpson's rule over each interval.
            let middle = (previous + x) / 2.0;
            integral += (x - previous) / 6.0 * (sensitivity(previous) + 4.0 * sensitivity(middle) + sensitivity(x));
            previous = x;
            integral
        })
        .collect();
    let last = speeds.len() - 1;
    move |x| {
        if x <= speeds[0] {
            return velocities[0] / speeds[0];
        }
        if x >= speeds[last] {
            return (velocities[last] + slopes[last] * (x - speeds[last])) / x;
        }
        let e = ilogb(x);
        let fraction = scalbn(x, -e) - 1.0;
        let index = ((f64::from(STEPS) * (f64::from(e - START) + fraction)) as usize).min(last - 1);
        let (x0, x1) = (speeds[index], speeds[index + 1]);
        let h = x1 - x0;
        let t = (x - x0) / h;
        let (t2, t3) = (t * t, t * t * t);
        let velocity = (2.0 * t3 - 3.0 * t2 + 1.0) * velocities[index]
            + (t3 - 2.0 * t2 + t) * h * slopes[index]
            + (-2.0 * t3 + 3.0 * t2) * velocities[index + 1]
            + (t3 - t2) * h * slopes[index + 1];
        velocity / x
    }
}
