//! Runs a mouse's reports through the accelerator: knows the mouse's DPI and
//! timing, and keeps the fractions of a count that a report leaves over.

use crate::accel::accelerator::Accelerator;
use crate::accel::{NORMALIZED_DPI, Profile, Vec2};
use glam::IVec2;
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;

/// What a mouse reports about itself, and how to time its reports.
#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceTiming {
    /// 0 when unknown: counts are then taken as counts at 1000 DPI.
    pub dpi: u32,
    /// Reports per second, 0 when unknown.
    pub polling_rate: u32,
    /// Take every report as one polling interval long, rather than measuring.
    pub lock_to_polling_rate: bool,
    /// The shortest and longest a report may count as, in milliseconds. The
    /// default shortest is half the interval of an 8000 Hz mouse.
    #[default(1000.0 / 8000.0 / 2.0)]
    pub time_min_ms: f64,
    #[default(100.0)]
    pub time_max_ms: f64,
}

/// One processed report.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// The counts to send on.
    pub counts: IVec2,
    /// In normalized counts per millisecond.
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

    /// How long a report that came `elapsed_ms` after the last one counts as.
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
        // Fractions of a count carry over to the next report.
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
