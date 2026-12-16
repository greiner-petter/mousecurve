use crate::accel::AccelArgs;
use crate::accel::float::{exponent_of, times_power_of_two};

const SHARPNESS_FOR_LINEAR_CLAMP: f64 = 16.0;

#[derive(Clone, Debug)]
pub struct SynchronousLegacy {
    log_motivity: f64,
    gamma_constant: f64,
    log_sync_speed: f64,
    sync_speed: f64,
    sharpness: f64,
    sharpness_reciprocal: f64,
    linear_clamp: bool,
    minimum: f64,
    maximum: f64,
}

impl SynchronousLegacy {
    pub fn new(args: &AccelArgs) -> Self {
        let log_motivity = args.motivity.ln();
        let sharpness = if args.smooth == 0.0 { SHARPNESS_FOR_LINEAR_CLAMP } else { 0.5 / args.smooth };
        Self {
            log_motivity,
            gamma_constant: args.gamma / log_motivity,
            log_sync_speed: args.sync_speed.ln(),
            sync_speed: args.sync_speed,
            sharpness,
            sharpness_reciprocal: 1.0 / sharpness,
            linear_clamp: sharpness >= SHARPNESS_FOR_LINEAR_CLAMP,
            minimum: 1.0 / args.motivity,
            maximum: args.motivity,
        }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        if self.linear_clamp {
            let log_space = self.gamma_constant * (x.ln() - self.log_sync_speed);
            return if log_space < -1.0 {
                self.minimum
            } else if log_space > 1.0 {
                self.maximum
            } else {
                (log_space * self.log_motivity).exp()
            };
        }
        if x == self.sync_speed {
            return 1.0;
        }
        let log_difference = x.ln() - self.log_sync_speed;
        let log_space = self.gamma_constant * log_difference.abs();
        let magnitude = log_space.powf(self.sharpness).tanh().powf(self.sharpness_reciprocal);
        let exponent = if log_difference > 0.0 { magnitude } else { -magnitude };
        (exponent * self.log_motivity).exp()
    }
}

#[derive(Clone, Copy, Debug)]
struct ExponentRange {
    start: i32,
    stop: i32,
    steps: i32,
}

impl ExponentRange {
    fn points(self) -> impl Iterator<Item = f64> {
        (0..self.stop - self.start)
            .flat_map(move |e| {
                let scale = times_power_of_two(1.0, e + self.start) / f64::from(self.steps);
                (0..self.steps).map(move |i| f64::from(i + self.steps) * scale)
            })
            .chain(std::iter::once(times_power_of_two(1.0, self.stop)))
    }
}

/// 16 points per doubling of speed (Raw Accel uses 8).
const TABLE_RANGE: ExponentRange = ExponentRange { start: -3, stop: 9, steps: 16 };

/// Gain mode needs the integral of the sensitivity (the output speed).
/// Like Raw Accel, it is precomputed at points spaced evenly per doubling of
/// speed. Between points Raw Accel interpolates linearly, which makes the gain
/// (the slope) jump at every point. Here each point also keeps the exact
/// slope, and cubic Hermite interpolation uses it, so the gain is continuous.
#[derive(Clone, Debug)]
pub struct SynchronousGain {
    speeds: Vec<f64>,
    velocities: Vec<f64>,
    slopes: Vec<f64>,
}

impl SynchronousGain {
    pub fn new(args: &AccelArgs) -> Self {
        let curve = SynchronousLegacy::new(args);
        let sensitivity = |x: f64| curve.sensitivity(x.max(f64::MIN_POSITIVE));
        let speeds: Vec<f64> = TABLE_RANGE.points().collect();
        let slopes: Vec<f64> = speeds.iter().map(|&x| sensitivity(x)).collect();
        let mut integral = 0.0;
        let mut previous = 0.0;
        let velocities = speeds
            .iter()
            .map(|&x| {
                // Simpson's rule over each interval.
                let middle = (previous + x) / 2.0;
                integral += (x - previous) / 6.0 * (sensitivity(previous) + 4.0 * sensitivity(middle) + sensitivity(x));
                previous = x;
                integral
            })
            .collect();
        Self { speeds, velocities, slopes }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        let range = TABLE_RANGE;
        let last = self.speeds.len() - 1;
        if x <= self.speeds[0] {
            return self.velocities[0] / self.speeds[0];
        }
        if x >= self.speeds[last] {
            return (self.velocities[last] + self.slopes[last] * (x - self.speeds[last])) / x;
        }
        let e = exponent_of(x);
        let whole = f64::from(e - range.start);
        let fraction = times_power_of_two(x, -e) - 1.0;
        let index = ((f64::from(range.steps) * (whole + fraction)) as usize).min(last - 1);
        let (x0, x1) = (self.speeds[index], self.speeds[index + 1]);
        let h = x1 - x0;
        let t = (x - x0) / h;
        let (t2, t3) = (t * t, t * t * t);
        let velocity = (2.0 * t3 - 3.0 * t2 + 1.0) * self.velocities[index]
            + (t3 - 2.0 * t2 + t) * h * self.slopes[index]
            + (-2.0 * t3 + 3.0 * t2) * self.velocities[index + 1]
            + (t3 - t2) * h * self.slopes[index + 1];
        velocity / x
    }
}
