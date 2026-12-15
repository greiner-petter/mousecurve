use crate::accel::{AccelArgs, Vec2};
use std::f64::consts::TAU;

#[derive(Clone, Debug)]
struct Step {
    at: Vec2,
    smooth_rate: f64,
}

impl Step {
    fn new(args: &AccelArgs) -> Self {
        let at = Vec2::new(args.cap.x, args.cap.y - 1.0);
        let rate_inverse = args.smooth * at.x;
        let smooth_rate = if rate_inverse < 1.0 { 0.0 } else { TAU / rate_inverse };
        Self { at, smooth_rate }
    }

    fn is_smooth(&self) -> bool {
        self.smooth_rate != 0.0
    }

    fn decay(&self, x: f64) -> f64 {
        (self.smooth_rate * (self.at.x - x)).exp()
    }

    fn smooth(&self, x: f64) -> f64 {
        self.at.y / (1.0 + self.decay(x))
    }

    fn smooth_antiderivative(&self, x: f64) -> f64 {
        self.at.y * (x + (1.0 + self.decay(x)).ln() / self.smooth_rate)
    }
}

#[derive(Clone, Debug)]
pub struct JumpLegacy {
    step: Step,
}

impl JumpLegacy {
    pub fn new(args: &AccelArgs) -> Self {
        Self { step: Step::new(args) }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        if self.step.is_smooth() {
            self.step.smooth(x) + 1.0
        } else if x < self.step.at.x {
            1.0
        } else {
            1.0 + self.step.at.y
        }
    }
}

#[derive(Clone, Debug)]
pub struct JumpGain {
    step: Step,
    constant: f64,
}

impl JumpGain {
    pub fn new(args: &AccelArgs) -> Self {
        let step = Step::new(args);
        let constant = if step.is_smooth() { -step.smooth_antiderivative(0.0) } else { 0.0 };
        Self { step, constant }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        if x <= 0.0 {
            1.0
        } else if self.step.is_smooth() {
            1.0 + (self.step.smooth_antiderivative(x) + self.constant) / x
        } else if x < self.step.at.x {
            1.0
        } else {
            1.0 + self.step.at.y * (x - self.step.at.x) / x
        }
    }
}
