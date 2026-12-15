use crate::accel::{Axis, Curve, NORMALIZED_DPI, Profile};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    pub input_speed: f64,
    pub sensitivity: f64,
    pub output_speed: f64,
    pub gain: f64,
}

const DERIVATIVE_STEP: f64 = 1e-3;

pub fn sample_curve(profile: &Profile, axis: Axis, speeds: impl IntoIterator<Item = f64>) -> Vec<CurvePoint> {
    let curve = Curve::new(profile.args(axis));
    let (range_weight, axis_ratio) = match axis {
        Axis::X => (profile.range_weights.x, 1.0),
        Axis::Y => (profile.range_weights.y, profile.yx_ratio),
    };
    let output_factor = profile.output_dpi / NORMALIZED_DPI * axis_ratio;
    let sensitivity = |speed: f64| curve.weighted_sensitivity(speed, range_weight) * output_factor;
    let output_speed = |speed: f64| sensitivity(speed) * speed;
    speeds
        .into_iter()
        .map(|speed| {
            let low = (speed - DERIVATIVE_STEP).max(0.0);
            let high = speed + DERIVATIVE_STEP;
            CurvePoint {
                input_speed: speed,
                sensitivity: sensitivity(speed),
                output_speed: output_speed(speed),
                gain: (output_speed(high) - output_speed(low)) / (high - low),
            }
        })
        .collect()
}
