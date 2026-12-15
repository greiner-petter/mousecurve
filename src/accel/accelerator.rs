use crate::accel::speed::{Distance, SpeedProcessor};
use crate::accel::{Curve, NORMALIZED_DPI, Profile, Vec2};
use std::f64::consts::FRAC_PI_2;

#[derive(Clone, Debug)]
struct Flags {
    rotate: bool,
    snap: bool,
    reference_angle: bool,
    clamp_speed: bool,
    directional_weight: bool,
    left_multiplier: bool,
    up_multiplier: bool,
}

impl Flags {
    fn new(profile: &Profile) -> Self {
        let snap = profile.snap_degrees != 0.0;
        let directional_weight = profile.speed.whole && profile.range_weights.x != profile.range_weights.y;
        Self {
            rotate: profile.rotation_degrees != 0.0,
            snap,
            reference_angle: snap || directional_weight,
            clamp_speed: profile.speed_max > 0.0 && profile.speed_min <= profile.speed_max,
            directional_weight,
            left_multiplier: profile.lr_ratio != 1.0,
            up_multiplier: profile.ud_ratio != 1.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Accelerator {
    profile: Profile,
    flags: Flags,
    rotation: Vec2,
    curve_x: Curve,
    curve_y: Curve,
    output_factor: f64,
    speed: SpeedProcessor,
}

impl Accelerator {
    pub fn new(profile: &Profile) -> Self {
        Self {
            flags: Flags::new(profile),
            rotation: Vec2::direction(profile.rotation_degrees),
            curve_x: Curve::new(&profile.accel_x),
            curve_y: Curve::new(&profile.accel_y),
            output_factor: profile.output_dpi / NORMALIZED_DPI,
            speed: SpeedProcessor::new(&profile.speed),
            profile: profile.clone(),
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn apply(&mut self, mut input: Vec2, dpi_factor: f64, time: f64) -> Vec2 {
        let profile = &self.profile;
        let flags = &self.flags;
        let ips_factor = dpi_factor / time;
        let mut reference_angle = 0.0;

        if flags.rotate {
            input = input.rotated(self.rotation);
        }

        if flags.reference_angle && input.y != 0.0 {
            if input.x == 0.0 {
                reference_angle = FRAC_PI_2;
            } else {
                reference_angle = (input.y / input.x).abs().atan();
                if flags.snap {
                    let snap = profile.snap_degrees.to_radians();
                    if reference_angle > FRAC_PI_2 - snap {
                        reference_angle = FRAC_PI_2;
                        input = Vec2::new(0.0, input.magnitude().copysign(input.y));
                    } else if reference_angle < snap {
                        reference_angle = 0.0;
                        input = Vec2::new(input.magnitude().copysign(input.x), 0.0);
                    }
                }
            }
        }

        if flags.clamp_speed {
            let speed = input.magnitude() * ips_factor;
            let ratio = speed.max(profile.speed_min).min(profile.speed_max) / speed;
            input = Vec2::new(input.x * ratio, input.y * ratio);
        }

        let weighted_velocity = Vec2::new(
            (input.x * ips_factor * profile.domain_weights.x).abs(),
            (input.y * ips_factor * profile.domain_weights.y).abs(),
        );

        if self.speed.distance == Distance::Separate {
            let speeds = self.speed.separate_speeds(weighted_velocity, time);
            let scale_x = self.curve_x.weighted_sensitivity(speeds.x, profile.range_weights.x);
            let scale_y = self.curve_y.weighted_sensitivity(speeds.y, profile.range_weights.y);
            let scale_x = self.speed.x.scale(scale_x, time);
            let scale_y = self.speed.y.scale(scale_y, time);
            input = Vec2::new(input.x * scale_x, input.y * scale_y);
            if let Some(smoother) = self.speed.x.output.as_mut() {
                input.x = smoother.smooth(input.x.abs(), time).copysign(input.x);
            }
            if let Some(smoother) = self.speed.y.output.as_mut() {
                input.y = smoother.smooth(input.y.abs(), time).copysign(input.y);
            }
        } else {
            let speed = self.speed.whole_speed(weighted_velocity, time);
            let mut weight = profile.range_weights.x;
            if flags.directional_weight {
                weight +=
                    2.0 / std::f64::consts::PI * reference_angle * (profile.range_weights.y - profile.range_weights.x);
            }
            let scale = self.curve_x.weighted_sensitivity(speed, weight);
            let scale = self.speed.x.scale(scale, time);
            input = Vec2::new(input.x * scale, input.y * scale);
            if let Some(smoother) = self.speed.x.output.as_mut() {
                let magnitude = input.magnitude();
                if magnitude > 0.0 {
                    let ratio = smoother.smooth(magnitude, time) / magnitude;
                    input = Vec2::new(input.x * ratio, input.y * ratio);
                }
            }
        }

        let dpi_adjustment = self.output_factor * dpi_factor;
        input.x *= dpi_adjustment;
        input.y *= dpi_adjustment * profile.yx_ratio;

        if flags.left_multiplier && input.x < 0.0 {
            input.x *= profile.lr_ratio;
        }
        if flags.up_multiplier && input.y < 0.0 {
            input.y *= profile.ud_ratio;
        }

        input
    }
}
