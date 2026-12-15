use crate::accel::{Accelerator, DEFAULT_TIME_MAX_MS, DEFAULT_TIME_MIN_MS, NORMALIZED_DPI, Profile, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceTiming {
    pub dpi: u32,
    pub polling_rate: u32,
    pub lock_to_polling_rate: bool,
    pub time_min_ms: f64,
    pub time_max_ms: f64,
}

impl Default for DeviceTiming {
    fn default() -> Self {
        Self {
            dpi: 0,
            polling_rate: 0,
            lock_to_polling_rate: false,
            time_min_ms: DEFAULT_TIME_MIN_MS,
            time_max_ms: DEFAULT_TIME_MAX_MS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub counts: (i32, i32),
    pub input_speed: f64,
    pub output_speed: f64,
}

#[derive(Clone, Debug)]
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
            carry: Vec2::default(),
        }
    }

    pub fn profile(&self) -> &Profile {
        self.accelerator.profile()
    }

    pub fn report_time(&self, elapsed_ms: f64) -> f64 {
        let (min, max) = self.time_range;
        if self.measure_time { elapsed_ms.max(min).min(max) } else { min }
    }

    pub fn process(&mut self, counts: (i32, i32), elapsed_ms: f64) -> Motion {
        let input = Vec2::new(f64::from(counts.0), f64::from(counts.1));
        if input.is_zero() {
            return Motion { counts, input_speed: 0.0, output_speed: 0.0 };
        }
        let time = self.report_time(elapsed_ms);
        let output = self.accelerator.apply(input, self.dpi_factor, time);
        let input_speed = input.magnitude() * self.dpi_factor / time;
        let output_speed = output.magnitude() / time;
        let carried = Vec2::new(output.x + self.carry.x, output.y + self.carry.y);
        let whole = Vec2::new(carried.x.trunc(), carried.y.trunc());
        let carry = Vec2::new(carried.x - whole.x, carried.y - whole.y);
        let representable = whole.x.abs() <= f64::from(i32::MAX) && whole.y.abs() <= f64::from(i32::MAX);
        let counts = if carry.x.abs() < 1.0 && carry.y.abs() < 1.0 && representable {
            self.carry = carry;
            (whole.x as i32, whole.y as i32)
        } else {
            counts
        };
        Motion { counts, input_speed, output_speed }
    }
}
