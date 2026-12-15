use crate::accel::{AccelArgs, CapMode, Vec2};

#[derive(Clone, Debug)]
struct ClassicShape {
    input_offset: f64,
    exponent: f64,
    accel_raised: f64,
}

impl ClassicShape {
    fn new(args: &AccelArgs, acceleration: f64) -> Self {
        Self {
            input_offset: args.input_offset,
            exponent: args.exponent_classic,
            accel_raised: acceleration.powf(args.exponent_classic - 1.0),
        }
    }

    fn base(&self, x: f64) -> f64 {
        self.accel_raised * (x - self.input_offset).powf(self.exponent) / x
    }
}

fn acceleration_through_point(x: f64, y: f64, args: &AccelArgs) -> f64 {
    let power = args.exponent_classic;
    (x * y * (x - args.input_offset).powf(-power)).powf(1.0 / (power - 1.0))
}

fn gain_at(x: f64, accel: f64, power: f64, offset: f64) -> f64 {
    power * (accel * (x - offset)).powf(power - 1.0)
}

fn gain_inverse(y: f64, accel: f64, power: f64, offset: f64) -> f64 {
    (accel * offset + (y / power).powf(1.0 / (power - 1.0))) / accel
}

fn acceleration_through_gain_point(x: f64, y: f64, power: f64, offset: f64) -> f64 {
    -(y / power).powf(1.0 / (power - 1.0)) / (offset - x)
}

fn signed(value: f64) -> (f64, f64) {
    if value < 0.0 { (-value, -1.0) } else { (value, 1.0) }
}

#[derive(Clone, Debug)]
pub struct ClassicLegacy {
    shape: ClassicShape,
    cap: f64,
    sign: f64,
}

impl ClassicLegacy {
    pub fn new(args: &AccelArgs) -> Self {
        match args.cap_mode {
            CapMode::InputOutput => {
                let (cap, sign) = signed(args.cap.y - 1.0);
                let acceleration = acceleration_through_point(args.cap.x, cap, args);
                Self { shape: ClassicShape::new(args, acceleration), cap, sign }
            }
            CapMode::Input => {
                let shape = ClassicShape::new(args, args.acceleration);
                let cap = if args.cap.x > 0.0 { shape.base(args.cap.x) } else { f64::MAX };
                Self { shape, cap, sign: 1.0 }
            }
            CapMode::Output => {
                let shape = ClassicShape::new(args, args.acceleration);
                let (cap, sign) = if args.cap.y > 0.0 { signed(args.cap.y - 1.0) } else { (f64::MAX, 1.0) };
                Self { shape, cap, sign }
            }
        }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        if x <= self.shape.input_offset {
            return 1.0;
        }
        self.sign * self.shape.base(x).min(self.cap) + 1.0
    }
}

#[derive(Clone, Debug)]
pub struct ClassicGain {
    shape: ClassicShape,
    cap: Vec2,
    constant: f64,
    sign: f64,
}

impl ClassicGain {
    pub fn new(args: &AccelArgs) -> Self {
        let power = args.exponent_classic;
        let offset = args.input_offset;
        let uncapped = Vec2::splat(f64::MAX);
        match args.cap_mode {
            CapMode::InputOutput => {
                let (cap_y, sign) = signed(args.cap.y - 1.0);
                let cap = Vec2::new(args.cap.x, cap_y);
                let acceleration = acceleration_through_gain_point(cap.x, cap.y, power, offset);
                Self::with_cap(ClassicShape::new(args, acceleration), cap, sign)
            }
            CapMode::Input => {
                let shape = ClassicShape::new(args, args.acceleration);
                if args.cap.x > 0.0 {
                    let cap = Vec2::new(args.cap.x, gain_at(args.cap.x, args.acceleration, power, offset));
                    Self::with_cap(shape, cap, 1.0)
                } else {
                    Self { shape, cap: uncapped, constant: 0.0, sign: 1.0 }
                }
            }
            CapMode::Output => {
                let shape = ClassicShape::new(args, args.acceleration);
                if args.cap.y <= 0.0 {
                    return Self { shape, cap: uncapped, constant: 0.0, sign: 1.0 };
                }
                let cap_y = args.cap.y - 1.0;
                if cap_y == 0.0 {
                    return Self { shape, cap: Vec2::new(0.0, 0.0), constant: 0.0, sign: 1.0 };
                }
                let (cap_y, sign) = signed(cap_y);
                let cap = Vec2::new(gain_inverse(cap_y, args.acceleration, power, offset), cap_y);
                Self::with_cap(shape, cap, sign)
            }
        }
    }

    fn with_cap(shape: ClassicShape, cap: Vec2, sign: f64) -> Self {
        let constant = (shape.base(cap.x) - cap.y) * cap.x;
        Self { shape, cap, constant, sign }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        if x <= self.shape.input_offset {
            return 1.0;
        }
        let output = if x < self.cap.x { self.shape.base(x) } else { self.constant / x + self.cap.y };
        self.sign * output + 1.0
    }
}
