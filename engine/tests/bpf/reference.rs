use glam::IVec2;
use mousecurve_core::accel::{Curve, Profile, Vec2};
use mousecurve_core::config::MouseSettings;
use std::f64::consts::{FRAC_2_PI, FRAC_PI_2};

const MAX_LP_NORM: f64 = 16.0;
const NORMALIZED_DPI: f64 = 1000.0;
const SHORTEST_INTERVAL_MS: f64 = 1.0 / 16.0;
const LONGEST_INTERVAL_MS: f64 = 100.0;
const SLOWEST_IN_TABLE: f64 = 1.0 / 1024.0;
const FASTEST_IN_TABLE: f64 = 32_768.0;
const HIGHEST_SENSITIVITY: f64 = 256.0;
const LARGEST_AVERAGE: f64 = 65_536.0;
const LONGEST_MOTION: f64 = 32_768.0;
const INPUT_TREND_HALFLIFE: f64 = 1.25;
const OUTPUT_TREND_HALFLIFE: f64 = 0.7;
const TREND_DAMPENING: f64 = 0.75;

#[derive(Default)]
struct Average {
    kept_per_ms: f64,
    trend_kept_per_ms: f64,
    largest: f64,
    total: f64,
    trend: f64,
}

impl Average {
    fn update(&mut self, value: f64, time: f64) -> f64 {
        let previous = self.total;
        let trend = self.trend * TREND_DAMPENING;
        let expected = (previous + trend * time).clamp(-self.largest, self.largest);
        let lowest = if previous < 0.0 || value < 0.0 { -self.largest } else { 0.0 };
        let highest = if previous > 0.0 || value > 0.0 { self.largest } else { 0.0 };
        self.total = (value + (expected - value) * self.kept_per_ms.powf(time)).clamp(lowest, highest);
        let new_trend = ((self.total - previous) / time).clamp(-self.largest, self.largest);
        self.trend = new_trend + (trend - new_trend) * self.trend_kept_per_ms.powf(time);
        self.total
    }
}

struct Filter(Option<[Average; 2]>);

impl Filter {
    fn new(halflife: f64, trend_halflife: Option<f64>, largest: f64) -> Self {
        let kept_per_ms = |halflife: f64| {
            let window = 0.5f64.powf(halflife.recip());
            [window, 1.0 - (1.0 - window).sqrt()]
        };
        let trends = trend_halflife.map_or([1.0; 2], kept_per_ms);
        Self((halflife > 0.0).then(|| {
            let totals = kept_per_ms(halflife);
            [0, 1].map(|i| Average {
                kept_per_ms: totals[i],
                trend_kept_per_ms: trends[i],
                largest,
                ..Average::default()
            })
        }))
    }

    fn smooth(&mut self, value: f64, time: f64) -> f64 {
        match &mut self.0 {
            Some([window, cutoff]) => {
                let value = value.clamp(-window.largest, window.largest);
                let (window, cutoff) = (window.update(value, time), cutoff.update(value, time));
                window.clamp(cutoff.min(0.0), cutoff.max(0.0))
            }
            None => value,
        }
    }
}

struct Axis {
    curve: Curve,
    speed: Filter,
    sensitivity: Filter,
}

impl Axis {
    fn sensitivity(&mut self, speed: f64, weight: f64, time: f64) -> f64 {
        let speed = self.speed.smooth(speed, time).clamp(SLOWEST_IN_TABLE, FASTEST_IN_TABLE);
        let change = self.curve.sensitivity(speed).clamp(-HIGHEST_SENSITIVITY, HIGHEST_SENSITIVITY) - 1.0;
        self.sensitivity.smooth((1.0 + change * weight).clamp(-HIGHEST_SENSITIVITY, HIGHEST_SENSITIVITY), time)
    }
}

fn norm(velocity: Vec2, p: f64) -> f64 {
    if p >= MAX_LP_NORM { velocity.max_element() } else { velocity.powf(p).element_sum().powf(p.recip()) }
}

pub struct Reference {
    profile: Profile,
    axes: [Axis; 2],
    motion: Filter,
    dpi_factor: f64,
    report_interval_ms: f64,
    limit: f64,
    elapsed_ms: f64,
    leftover: Vec2,
}

impl Reference {
    pub fn new(profile: &Profile, mouse: &MouseSettings, limit: i32) -> Self {
        let smoothing = &profile.speed;
        let dpi_factor = if mouse.dpi > 0 { NORMALIZED_DPI / f64::from(mouse.dpi) } else { 1.0 };
        let axis = |args| Axis {
            curve: Curve::new(args),
            speed: Filter::new(smoothing.input_smooth_halflife, Some(INPUT_TREND_HALFLIFE), LARGEST_AVERAGE),
            sensitivity: Filter::new(smoothing.scale_smooth_halflife, None, LARGEST_AVERAGE),
        };
        Self {
            axes: [axis(&profile.accel_x), axis(&profile.accel_y)],
            motion: Filter::new(
                smoothing.output_smooth_halflife,
                Some(OUTPUT_TREND_HALFLIFE),
                LARGEST_AVERAGE / dpi_factor,
            ),
            profile: profile.clone(),
            dpi_factor,
            report_interval_ms: if mouse.polling_rate > 0 { 1000.0 / f64::from(mouse.polling_rate) } else { 0.0 },
            limit: f64::from(limit),
            elapsed_ms: 0.0,
            leftover: Vec2::ZERO,
        }
    }

    pub fn process(&mut self, counts: IVec2, elapsed_ms: f64) -> (IVec2, f64) {
        self.elapsed_ms += elapsed_ms;
        if counts == IVec2::ZERO {
            return (counts, 0.0);
        }
        let elapsed_ms = std::mem::take(&mut self.elapsed_ms);
        let time = elapsed_ms.max(self.report_interval_ms).clamp(SHORTEST_INTERVAL_MS, LONGEST_INTERVAL_MS);
        let speed = counts.as_dvec2().length() * self.dpi_factor / time;
        if elapsed_ms >= LONGEST_INTERVAL_MS {
            self.leftover -= self.leftover.floor();
        }
        let total = self.accelerate(counts.as_dvec2(), time) + self.leftover;
        let output = total.floor().clamp(Vec2::splat(-self.limit), Vec2::splat(self.limit));
        self.leftover = (total - output).clamp(Vec2::splat(-self.limit), Vec2::splat(self.limit));
        (output.as_ivec2(), speed)
    }

    fn accelerate(&mut self, counts: Vec2, time: f64) -> Vec2 {
        let p = &self.profile;
        let counts_to_speed = self.dpi_factor / time;
        let mut motion = Vec2::from_angle(p.rotation_degrees.to_radians()).rotate(counts);

        let mut angle = motion.y.abs().atan2(motion.x.abs());
        let snap = p.snap_degrees.to_radians();
        if angle > FRAC_PI_2 - snap {
            angle = FRAC_PI_2;
            motion = Vec2::new(0.0, motion.length().copysign(motion.y));
        } else if angle < snap {
            angle = 0.0;
            motion = Vec2::new(motion.length().copysign(motion.x), 0.0);
        }

        let fastest = if p.speed_max > 0.0 { p.speed_max } else { f64::INFINITY };
        motion = motion.clamp_length(p.speed_min / counts_to_speed, fastest / counts_to_speed);

        let speed = (motion * counts_to_speed * p.domain_weights).abs().min(Vec2::splat(FASTEST_IN_TABLE));
        let longest = LONGEST_MOTION / self.dpi_factor;
        let mut sensitivity = 1.0;
        if p.speed.whole {
            let axis = &mut self.axes[0];
            let weight = p.range_weights.x + FRAC_2_PI * angle * (p.range_weights.y - p.range_weights.x);
            sensitivity = axis.sensitivity(norm(speed, p.speed.lp_norm), weight, time);
        } else {
            for (i, axis) in self.axes.iter_mut().enumerate() {
                motion[i] = (motion[i] * axis.sensitivity(speed[i], p.range_weights[i], time)).clamp(-longest, longest);
            }
        }
        if self.motion.0.is_none() {
            motion = (motion * sensitivity).clamp(Vec2::splat(-longest), Vec2::splat(longest));
        } else {
            let length = motion.length();
            let smoothed = self.motion.smooth((length * sensitivity).clamp(-longest, longest), time);
            if length > 0.0 {
                motion *= smoothed / length;
            }
        }

        let ratios = Vec2::new(
            if motion.x < 0.0 { p.lr_ratio } else { 1.0 },
            p.yx_ratio * if motion.y < 0.0 { p.ud_ratio } else { 1.0 },
        );
        motion * ratios * p.sensitivity * self.dpi_factor
    }
}
