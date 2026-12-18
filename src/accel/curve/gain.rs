//! Gain mode: the settings shape the gain, the slope of output speed over
//! input speed, instead of the sensitivity. The sensitivity is then the
//! output speed (the integral of the gain) over the input speed.

/// The table's speeds run from 2^START to 2^STOP counts per millisecond,
/// STEPS of them per doubling.
const START: f64 = -16.0;
const STOP: f64 = 12.0;
const STEPS: f64 = 16.0;

/// The output speed at evenly spaced (per doubling) input speeds, worked out
/// once. Between them cubic Hermite interpolation uses the exact gain as the
/// slope, so the gain stays continuous.
#[derive(Debug)]
pub struct GainTable {
    speeds: Vec<f64>,
    outputs: Vec<f64>,
    gains: Vec<f64>,
}

impl GainTable {
    pub fn new(gain: impl Fn(f64) -> f64) -> Self {
        let count = ((STOP - START) * STEPS) as usize + 1;
        let speeds: Vec<f64> = (0..count).map(|i| (START + i as f64 / STEPS).exp2()).collect();
        let gains = speeds.iter().map(|&x| gain(x)).collect();
        let mut output = 0.0;
        let mut previous = 0.0;
        let outputs = speeds
            .iter()
            .map(|&x| {
                // Simpson's rule over each interval.
                let middle = (previous + x) / 2.0;
                output += (x - previous) / 6.0 * (gain(previous) + 4.0 * gain(middle) + gain(x));
                previous = x;
                output
            })
            .collect();
        Self { speeds, outputs, gains }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        let (speeds, outputs, gains) = (&self.speeds, &self.outputs, &self.gains);
        let last = speeds.len() - 1;
        if x <= speeds[0] {
            return outputs[0] / speeds[0];
        }
        if x >= speeds[last] {
            return (outputs[last] + gains[last] * (x - speeds[last])) / x;
        }
        let i = (((x.log2() - START) * STEPS) as usize).min(last - 1);
        let (x0, x1) = (speeds[i], speeds[i + 1]);
        let h = x1 - x0;
        let t = (x - x0) / h;
        let (t2, t3) = (t * t, t * t * t);
        let output = (2.0 * t3 - 3.0 * t2 + 1.0) * outputs[i]
            + (t3 - 2.0 * t2 + t) * h * gains[i]
            + (-2.0 * t3 + 3.0 * t2) * outputs[i + 1]
            + (t3 - t2) * h * gains[i + 1];
        output / x
    }
}
