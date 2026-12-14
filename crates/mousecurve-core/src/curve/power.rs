use crate::{AccelArgs, CapMode, Vec2};

#[derive(Clone, Debug)]
struct PowerShape {
    exponent: f64,
    scale: f64,
    offset: Vec2,
    constant: f64,
}

impl PowerShape {
    fn new(args: &AccelArgs) -> Self {
        let exponent = args.exponent_power;
        let scale = match args.cap_mode {
            CapMode::InputOutput if args.gain => scale_through_gain_point(args.cap.x, args.cap.y, exponent),
            CapMode::InputOutput => {
                return Self {
                    exponent,
                    scale: scale_through_output_point(args.cap.x, args.cap.y, exponent, 0.0),
                    offset: Vec2::default(),
                    constant: 0.0,
                };
            }
            _ => args.scale,
        };
        let offset = Vec2::new(gain_inverse(args.output_offset, exponent, scale), args.output_offset);
        let constant = offset.x * offset.y * exponent / (exponent + 1.0);
        Self { exponent, scale, offset, constant }
    }

    fn base(&self, x: f64) -> f64 {
        if x <= self.offset.x {
            self.offset.y
        } else {
            (self.scale * x).powf(self.exponent) + self.constant / x
        }
    }
}

fn gain_at(input: f64, power: f64, scale: f64) -> f64 {
    (power + 1.0) * (input * scale).powf(power)
}

fn gain_inverse(gain: f64, power: f64, scale: f64) -> f64 {
    (gain / (power + 1.0)).powf(1.0 / power) / scale
}

fn scale_through_gain_point(input: f64, gain: f64, power: f64) -> f64 {
    (gain / (power + 1.0)).powf(1.0 / power) / input
}

fn scale_through_output_point(input: f64, output: f64, power: f64, constant: f64) -> f64 {
    (output - constant / input).powf(1.0 / power) / input
}

#[derive(Clone, Debug)]
pub struct PowerLegacy {
    shape: PowerShape,
    cap: f64,
}

impl PowerLegacy {
    pub fn new(args: &AccelArgs) -> Self {
        let shape = PowerShape::new(args);
        let cap = match args.cap_mode {
            CapMode::InputOutput => args.cap.y,
            CapMode::Input if args.cap.x > 0.0 => shape.base(args.cap.x),
            CapMode::Output if args.cap.y > 0.0 => args.cap.y,
            _ => f64::MAX,
        };
        Self { shape, cap }
    }

    pub fn sensitivity(&self, speed: f64) -> f64 {
        self.shape.base(speed).min(self.cap)
    }
}

#[derive(Clone, Debug)]
pub struct PowerGain {
    shape: PowerShape,
    cap: Vec2,
    constant: f64,
}

impl PowerGain {
    pub fn new(args: &AccelArgs) -> Self {
        let shape = PowerShape::new(args);
        let exponent = args.exponent_power;
        let cap = match args.cap_mode {
            CapMode::InputOutput => args.cap,
            CapMode::Input if args.cap.x > 0.0 => {
                if args.cap.x <= shape.offset.x {
                    let cap = Vec2::new(0.0, shape.offset.y);
                    return Self { shape, cap, constant: 0.0 };
                }
                Vec2::new(args.cap.x, gain_at(args.cap.x, exponent, shape.scale))
            }
            CapMode::Output if args.cap.y > 0.0 => {
                Vec2::new(gain_inverse(args.cap.y, exponent, shape.scale), args.cap.y)
            }
            _ => Vec2::splat(f64::MAX),
        };
        let constant = (shape.base(cap.x) - cap.y) * cap.x;
        Self { shape, cap, constant }
    }

    pub fn sensitivity(&self, speed: f64) -> f64 {
        if speed < self.cap.x {
            self.shape.base(speed)
        } else {
            self.cap.y + self.constant / speed
        }
    }
}
