use crate::AccelArgs;
use crate::float::{exponent_of, lerp, times_power_of_two};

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
    const fn len(self) -> usize {
        ((self.stop - self.start) * self.steps + 1) as usize
    }

    fn points(self) -> impl Iterator<Item = f64> {
        (0..self.stop - self.start)
            .flat_map(move |e| {
                let scale = times_power_of_two(1.0, e + self.start) / f64::from(self.steps);
                (0..self.steps).map(move |i| f64::from(i + self.steps) * scale)
            })
            .chain(std::iter::once(times_power_of_two(1.0, self.stop)))
    }
}

const TABLE_RANGE: ExponentRange = ExponentRange { start: -3, stop: 9, steps: 8 };
const PARTITIONS_PER_POINT: i32 = 2;

#[derive(Clone, Debug)]
pub struct SynchronousGain {
    velocities: Vec<f32>,
    first_speed: f64,
}

impl SynchronousGain {
    pub fn new(args: &AccelArgs) -> Self {
        let sensitivity = SynchronousLegacy::new(args);
        let mut integral = 0.0;
        let mut previous = 0.0;
        let velocities = TABLE_RANGE
            .points()
            .map(|x| {
                let interval = (x - previous) / f64::from(PARTITIONS_PER_POINT);
                for i in 1..=PARTITIONS_PER_POINT {
                    integral += sensitivity.sensitivity(previous + f64::from(i) * interval) * interval;
                }
                previous = x;
                integral as f32
            })
            .collect();
        Self { velocities, first_speed: times_power_of_two(1.0, TABLE_RANGE.start) }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        let range = TABLE_RANGE;
        let e = exponent_of(x).min(range.stop - 1);
        if e >= range.start {
            let whole = f64::from(e - range.start);
            let fraction = times_power_of_two(x, -e) - 1.0;
            let position = f64::from(range.steps) * (whole + fraction);
            let index = (position as usize).min(range.len() - 2);
            let velocity = lerp(
                f64::from(self.velocities[index]),
                f64::from(self.velocities[index + 1]),
                position - index as f64,
            );
            return velocity / x;
        }
        f64::from(self.velocities[0]) / self.first_speed
    }
}
