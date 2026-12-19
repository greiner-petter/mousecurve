use crate::accel::accelerator::Accelerator;
use crate::accel::{Profile, Vec2};
use glam::IVec2;
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;

const NORMALIZED_DPI: f64 = 1000.0;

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
}

pub struct Pipeline {
    accelerator: Accelerator,
    dpi_factor: f64,
    time_range: (f64, f64),
    carry: Vec2,
}

impl DeviceTiming {
    pub fn dpi_factor(&self) -> f64 {
        if self.dpi > 0 { NORMALIZED_DPI / f64::from(self.dpi) } else { 1.0 }
    }

    pub fn time_range_ms(&self) -> (f64, f64) {
        let interval = (self.polling_rate > 0).then(|| 1000.0 / f64::from(self.polling_rate));
        match interval {
            Some(interval) if self.lock_to_polling_rate => (interval, interval),
            Some(interval) => (interval, self.time_max_ms),
            None => (self.time_min_ms, self.time_max_ms),
        }
    }
}

impl Pipeline {
    pub fn new(profile: &Profile, timing: &DeviceTiming) -> Self {
        Self {
            accelerator: Accelerator::new(profile),
            dpi_factor: timing.dpi_factor(),
            time_range: timing.time_range_ms(),
            carry: Vec2::ZERO,
        }
    }

    pub(crate) fn report_time(&self, elapsed_ms: f64) -> f64 {
        let (min, max) = self.time_range;
        // Not `clamp`, which panics when a slow polling rate puts min above max.
        elapsed_ms.max(min).min(max)
    }

    pub fn process(&mut self, counts: IVec2, elapsed_ms: f64) -> Motion {
        let input = counts.as_dvec2();
        let time = self.report_time(elapsed_ms);
        let output = self.accelerator.apply(input, self.dpi_factor, time);
        let input_speed = input.length() * self.dpi_factor / time;
        let carried = output + self.carry;
        let counts = if carried.is_finite() {
            self.carry = carried.fract();
            carried.trunc().as_ivec2()
        } else {
            counts
        };
        Motion { counts, input_speed }
    }
}
