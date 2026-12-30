//! Raw Accel's math in floating point, to compare the kernel program's integers with.
use crate::smoothing::Smoothing;
use glam::IVec2;
use mousecurve_core::accel::{Curve, Profile, Vec2};
use mousecurve_core::config::MouseSettings;
use std::f64::consts::{FRAC_2_PI, FRAC_PI_2};

const MAX_LP_NORM: f64 = 16.0;
const NORMALIZED_DPI: f64 = 1000.0;
const TIME_MIN_MS: f64 = 1000.0 / 8000.0 / 2.0;
const TIME_MAX_MS: f64 = 100.0;

fn norm(velocity: Vec2, p: f64) -> f64 {
    if p <= 0.0 || p >= MAX_LP_NORM {
        velocity.max_element()
    } else if p == 2.0 {
        velocity.length()
    } else {
        velocity.powf(p).element_sum().powf(p.recip())
    }
}

struct Accelerator {
    profile: Profile,
    rotation: Vec2,
    curves: [Curve; 2],
    smoothing: [Smoothing; 2],
}

impl Accelerator {
    fn new(profile: &Profile) -> Self {
        Self {
            rotation: Vec2::from_angle(profile.rotation_degrees.to_radians()),
            curves: [Curve::new(&profile.accel_x), Curve::new(&profile.accel_y)],
            smoothing: [Smoothing::new(&profile.speed), Smoothing::new(&profile.speed)],
            profile: profile.clone(),
        }
    }

    fn apply(&mut self, input: Vec2, dpi_factor: f64, time: f64) -> Vec2 {
        if input == Vec2::ZERO {
            return input;
        }
        let p = &self.profile;
        let speed_factor = dpi_factor / time;
        let mut input = self.rotation.rotate(input);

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
            let speed = smoothing.input.smooth(norm(velocity, p.speed.lp_norm), time);
            let weight = p.range_weights.x + FRAC_2_PI * angle * (p.range_weights.y - p.range_weights.x);
            input *= smoothing.scale.smooth(self.curves[0].weighted_sensitivity(speed, weight), time);
            let length = input.length();
            if length > 0.0 {
                input *= smoothing.output.smooth(length, time) / length;
            }
        } else {
            for axis in 0..2 {
                let smoothing = &mut self.smoothing[axis];
                let speed = smoothing.input.smooth(velocity[axis], time);
                let scale =
                    smoothing.scale.smooth(self.curves[axis].weighted_sensitivity(speed, p.range_weights[axis]), time);
                let value = input[axis] * scale;
                input[axis] = smoothing.output.smooth(value.abs(), time).copysign(value);
            }
        }

        let scale = p.sensitivity * dpi_factor;
        input *= Vec2::new(scale, scale * p.yx_ratio);
        if input.x < 0.0 {
            input.x *= p.lr_ratio;
        }
        if input.y < 0.0 {
            input.y *= p.ud_ratio;
        }
        input
    }
}

pub struct Motion {
    pub counts: IVec2,
    pub input_speed: f64,
}

pub struct Pipeline {
    accelerator: Accelerator,
    dpi_factor: f64,
    time_min: f64,
    carry: Vec2,
}

impl Pipeline {
    pub fn new(profile: &Profile, mouse: &MouseSettings) -> Self {
        Self {
            accelerator: Accelerator::new(profile),
            dpi_factor: if mouse.dpi > 0 { NORMALIZED_DPI / f64::from(mouse.dpi) } else { 1.0 },
            time_min: if mouse.polling_rate > 0 { 1000.0 / f64::from(mouse.polling_rate) } else { TIME_MIN_MS },
            carry: Vec2::ZERO,
        }
    }

    pub fn process(&mut self, counts: IVec2, elapsed_ms: f64) -> Motion {
        let input = counts.as_dvec2();
        let time = elapsed_ms.max(self.time_min).min(TIME_MAX_MS);
        let carried = self.accelerator.apply(input, self.dpi_factor, time) + self.carry;
        self.carry = carried.fract();
        Motion { counts: carried.trunc().as_ivec2(), input_speed: input.length() * self.dpi_factor / time }
    }
}
