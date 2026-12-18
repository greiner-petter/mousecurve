//! Turns one report's motion into accelerated motion.

use crate::accel::smoothing::Smoothing;
use crate::accel::{Curve, NORMALIZED_DPI, Profile, Vec2};
use std::f64::consts::{FRAC_2_PI, FRAC_PI_2};

/// From this p on, the Lp norm is taken as the larger of the two axes.
const MAX_LP_NORM: f64 = 16.0;

/// The Lp norm of a velocity whose components are not negative.
fn norm(velocity: Vec2, p: f64) -> f64 {
    if p <= 0.0 || p >= MAX_LP_NORM {
        velocity.max_element()
    } else if p == 2.0 {
        velocity.length()
    } else {
        velocity.powf(p).element_sum().powf(p.recip())
    }
}

#[derive(Debug)]
pub struct Accelerator {
    profile: Profile,
    rotation: Vec2,
    /// The horizontal and vertical curve; with a whole speed only the first.
    curves: [Curve; 2],
    smoothing: [Smoothing; 2],
}

impl Accelerator {
    pub fn new(profile: &Profile) -> Self {
        Self {
            rotation: Vec2::from_angle(profile.rotation_degrees.to_radians()),
            curves: [Curve::new(&profile.accel_x), Curve::new(&profile.accel_y)],
            smoothing: [Smoothing::new(&profile.speed), Smoothing::new(&profile.speed)],
            profile: profile.clone(),
        }
    }

    /// Accelerates `input` counts. `dpi_factor` turns counts into counts at
    /// [`NORMALIZED_DPI`], and `time` is the milliseconds the motion took.
    pub fn apply(&mut self, input: Vec2, dpi_factor: f64, time: f64) -> Vec2 {
        if input == Vec2::ZERO {
            return input;
        }
        let p = &self.profile;
        // Turns counts into speed: normalized counts per millisecond.
        let speed_factor = dpi_factor / time;
        let mut input = self.rotation.rotate(input);

        // Angle from the horizontal, 0 to π/2.
        let mut angle = input.y.abs().atan2(input.x.abs());
        let snap = p.snap_degrees.to_radians();
        if angle > FRAC_PI_2 - snap {
            angle = FRAC_PI_2;
            input = Vec2::new(0.0, input.length().copysign(input.y));
        } else if angle < snap {
            angle = 0.0;
            input = Vec2::new(input.length().copysign(input.x), 0.0);
        }

        if p.speed_max > 0.0 && p.speed_min <= p.speed_max {
            input = input.clamp_length(p.speed_min / speed_factor, p.speed_max / speed_factor);
        }

        let velocity = (input * speed_factor * p.domain_weights).abs();
        if p.speed.whole {
            let smoothing = &mut self.smoothing[0];
            let speed = smoothing.input(norm(velocity, p.speed.lp_norm), time);
            // Between the range weights by direction: x when horizontal, y
            // when vertical.
            let weight = p.range_weights.x + FRAC_2_PI * angle * (p.range_weights.y - p.range_weights.x);
            input *= smoothing.scale(self.curves[0].weighted_sensitivity(speed, weight), time);
            let length = input.length();
            if length > 0.0 {
                input *= smoothing.output(length, time) / length;
            }
        } else {
            for axis in 0..2 {
                let smoothing = &mut self.smoothing[axis];
                let speed = smoothing.input(velocity[axis], time);
                let scale = smoothing.scale(self.curves[axis].weighted_sensitivity(speed, p.range_weights[axis]), time);
                let value = input[axis] * scale;
                input[axis] = smoothing.output(value.abs(), time).copysign(value);
            }
        }

        let dpi = p.output_dpi / NORMALIZED_DPI * dpi_factor;
        input *= Vec2::new(dpi, dpi * p.yx_ratio);
        if input.x < 0.0 {
            input.x *= p.lr_ratio;
        }
        if input.y < 0.0 {
            input.y *= p.ud_ratio;
        }
        input
    }
}
