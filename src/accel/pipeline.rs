use crate::accel::accelerator::Accelerator;
use crate::accel::{NORMALIZED_DPI, Profile, Vec2};
use glam::IVec2;
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;

#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceTiming {
    pub dpi: u32,
    pub polling_rate: u32,
    pub lock_to_polling_rate: bool,
    #[default(1000.0 / 8000.0 / 2.0)]
    pub time_min_ms: f64,
    #[default(100.0)]
    pub time_max_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub counts: IVec2,
    pub input_speed: f64,
    pub output_speed: f64,
}

#[derive(Debug)]
pub struct Pipeline {
    accelerator: Accelerator,
    dpi_factor: f64,
    time_range: (f64, f64),
    measure_time: bool,
    carry: Vec2,
}

impl Pipeline {
    pub fn new(profile: &Profile, timing: &DeviceTiming) -> Self {
        let rate_given = timing.polling_rate > 0;
        let measure_time = !(timing.lock_to_polling_rate && rate_given);
        let time_range = if !measure_time {
            let interval = 1000.0 / f64::from(timing.polling_rate);
            (interval, interval)
        } else if rate_given {
            (1000.0 / f64::from(timing.polling_rate), timing.time_max_ms)
        } else {
            (timing.time_min_ms, timing.time_max_ms)
        };
        Self {
            accelerator: Accelerator::new(profile),
            dpi_factor: if timing.dpi > 0 { NORMALIZED_DPI / f64::from(timing.dpi) } else { 1.0 },
            time_range,
            measure_time,
            carry: Vec2::ZERO,
        }
    }

    pub fn report_time(&self, elapsed_ms: f64) -> f64 {
        let (min, max) = self.time_range;
        // Not `clamp`, which panics when a slow polling rate puts min above max.
        if self.measure_time { elapsed_ms.max(min).min(max) } else { min }
    }

    pub fn process(&mut self, counts: IVec2, elapsed_ms: f64) -> Motion {
        let input = counts.as_dvec2();
        let time = self.report_time(elapsed_ms);
        let output = self.accelerator.apply(input, self.dpi_factor, time);
        let input_speed = input.length() * self.dpi_factor / time;
        let output_speed = output.length() / time;
        let carried = output + self.carry;
        let counts = if carried.is_finite() {
            self.carry = carried.fract();
            carried.trunc().as_ivec2()
        } else {
            counts
        };
        Motion { counts, input_speed, output_speed }
    }
}
