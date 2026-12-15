use crate::accel::AccelArgs;

#[derive(Clone, Debug)]
struct Decay {
    offset: f64,
    rate: f64,
    limit: f64,
}

impl Decay {
    fn new(args: &AccelArgs) -> Self {
        let limit = args.limit - 1.0;
        Self { offset: args.input_offset, rate: args.decay_rate / limit.abs(), limit }
    }
}

#[derive(Clone, Debug)]
pub struct NaturalLegacy {
    decay: Decay,
}

impl NaturalLegacy {
    pub fn new(args: &AccelArgs) -> Self {
        Self { decay: Decay::new(args) }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        let Decay { offset, rate, limit } = self.decay;
        if x <= offset {
            return 1.0;
        }
        let offset_x = offset - x;
        let decay = (rate * offset_x).exp();
        limit * (1.0 - (offset - decay * offset_x) / x) + 1.0
    }
}

#[derive(Clone, Debug)]
pub struct NaturalGain {
    decay: Decay,
    constant: f64,
}

impl NaturalGain {
    pub fn new(args: &AccelArgs) -> Self {
        let decay = Decay::new(args);
        let constant = -decay.limit / decay.rate;
        Self { decay, constant }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        let Decay { offset, rate, limit } = self.decay;
        if x <= offset {
            return 1.0;
        }
        let offset_x = offset - x;
        let decay = (rate * offset_x).exp();
        let output = limit * (decay / rate - offset_x) + self.constant;
        output / x + 1.0
    }
}
