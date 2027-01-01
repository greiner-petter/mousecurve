use crate::kernel::Report;
use glam::IVec2;
use mousecurve_core::accel::{AccelArgs, CapMode, Mode, Profile, SpeedArgs, Vec2};
use mousecurve_core::config::{MouseSettings, validate_profile};

const MODES: [Mode; 8] = [
    Mode::NoAccel,
    Mode::Classic,
    Mode::Jump,
    Mode::Natural,
    Mode::Synchronous,
    Mode::Motivity,
    Mode::Power,
    Mode::Lookup,
];

pub struct Random(u64);

impl Random {
    pub fn new() -> Self {
        Self(0x9e37_79b9_7f4a_7c15)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn integer(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low + 1) as u64) as i32
    }

    fn flag(&mut self) -> bool {
        self.next() >> 63 == 1
    }

    fn pick<T: Copy>(&mut self, options: &[T]) -> T {
        options[self.integer(0, options.len() as i32 - 1) as usize]
    }

    fn sometimes(&mut self, usual: f64, low: f64, high: f64) -> f64 {
        if self.flag() { self.between(low, high) } else { usual }
    }

    fn weight(&mut self) -> f64 {
        let unusual = self.between(0.01, 100.0);
        self.pick(&[1.0, 1.0, unusual, 0.0])
    }

    fn curve(&mut self) -> AccelArgs {
        let gain = self.flag();
        let mut lookup_point = |slowest, fastest, lowest, highest| {
            let speed = self.between(slowest, fastest);
            let sensitivity = self.between(lowest, highest);
            [speed, if gain { speed * sensitivity } else { sensitivity }]
        };
        let lookup_points = vec![
            lookup_point(0.5, 5.0, -1.5, 1.5),
            lookup_point(6.0, 20.0, 1.5, 3.0),
            lookup_point(21.0, 90.0, 3.0, 4.0),
        ];
        let mode = self.pick(&MODES);
        let lowest_cap = if mode == Mode::Jump { -2.0 } else { 1.1 };
        AccelArgs {
            mode,
            gain,
            input_offset: self.sometimes(0.0, 0.0, 10.0),
            output_offset: self.sometimes(0.0, 0.0, 1.0),
            acceleration: self.between(0.001, 0.2),
            decay_rate: self.between(0.01, 0.5),
            gamma: self.between(-3.0, 3.0),
            motivity: self.between(0.3, 3.0),
            exponent_classic: self.between(1.5, 3.0),
            scale: self.between(0.1, 3.0),
            exponent_power: self.between(0.02, 0.8),
            limit: self.between(-2.0, 4.0),
            sync_speed: self.between(1.0, 30.0),
            growth_rate: self.between(0.2, 2.0),
            midpoint: self.between(1.0, 30.0),
            smooth: self.between(0.2, 3.0),
            cap: Vec2::new(self.between(1.0, 60.0), self.between(lowest_cap, 5.0)),
            cap_mode: self.pick(&[CapMode::Input, CapMode::Output, CapMode::InputOutput]),
            lookup_points,
        }
    }

    pub fn profile(&mut self) -> Profile {
        loop {
            let highest_norm = self.pick(&[0.2, 20.0]);
            let profile = Profile {
                domain_weights: Vec2::new(self.weight(), self.weight()),
                range_weights: Vec2::new(self.sometimes(1.0, 0.0, 2.0), self.sometimes(1.0, 0.0, 2.0))
                    * self.pick(&[1.0, -1.0]),
                accel_x: self.curve(),
                accel_y: self.curve(),
                linked_from: None,
                speed: SpeedArgs {
                    whole: self.flag(),
                    lp_norm: self.sometimes(2.0, 0.1, highest_norm),
                    input_smooth_halflife: self.sometimes(0.0, 0.3, 20.0),
                    scale_smooth_halflife: self.sometimes(0.0, 0.3, 20.0),
                    output_smooth_halflife: self.sometimes(0.0, 0.3, 20.0),
                },
                sensitivity: self.sometimes(1.0, -3.0, 3.0),
                yx_ratio: self.sometimes(1.0, -3.0, 3.0),
                lr_ratio: self.sometimes(1.0, -3.0, 3.0),
                ud_ratio: self.sometimes(1.0, -3.0, 3.0),
                rotation_degrees: self.sometimes(0.0, -180.0, 180.0),
                snap_degrees: self.sometimes(0.0, 0.0, 45.0),
                speed_min: self.sometimes(0.0, 0.0, 5.0),
                speed_max: self.sometimes(0.0, 5.0, 80.0),
            };
            if validate_profile(&profile).is_ok() {
                return profile;
            }
        }
    }

    pub fn mouse(&mut self) -> MouseSettings {
        MouseSettings {
            dpi: self.pick(&[0, 400, 800, 1600, 3200, 26_000, 65_000, 100_000]),
            polling_rate: self.pick(&[0, 125, 500, 1000, 8000, u32::MAX]),
            ..MouseSettings::default()
        }
    }

    pub fn report(&mut self) -> Report {
        Report { bit: self.integer(0, 24) as u32, size: self.integer(8, 16) as u32 }
    }

    pub fn counts(&mut self, dpi: u32, limit: i32) -> IVec2 {
        let fast = (dpi as i32 * 3 / 10).max(300);
        let reach = self.pick(&[2, 10, 60, 300, fast]).min(limit);
        IVec2::new(self.integer(-reach, reach), self.integer(-reach, reach))
    }

    pub fn elapsed_ms(&mut self) -> f64 {
        let longest = self.pick(&[0.2, 1.0, 1.0, 4.0, 4.0, 200.0]);
        self.between(0.0, longest)
    }
}
