use crate::accel::smoothing::{LinearEma, SimpleEma};
use crate::accel::{MAX_LP_NORM, SpeedArgs, Vec2};

const INPUT_TREND_HALFLIFE: f64 = 1.25;
const OUTPUT_TREND_HALFLIFE: f64 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distance {
    Euclidean,
    Separate,
    Max,
    Lp,
}

#[derive(Clone, Debug, Default)]
pub struct AxisSmoothing {
    pub input: Option<LinearEma>,
    pub scale: Option<SimpleEma>,
    pub output: Option<LinearEma>,
}

impl AxisSmoothing {
    fn new(args: &SpeedArgs) -> Self {
        let positive = |halflife: f64| (halflife > 0.0).then_some(halflife);
        Self {
            input: positive(args.input_smooth_halflife).map(|h| LinearEma::new(h, INPUT_TREND_HALFLIFE)),
            scale: positive(args.scale_smooth_halflife).map(SimpleEma::new),
            output: positive(args.output_smooth_halflife).map(|h| LinearEma::new(h, OUTPUT_TREND_HALFLIFE)),
        }
    }

    pub fn input(&mut self, speed: f64, time: f64) -> f64 {
        self.input.as_mut().map_or(speed, |s| s.smooth(speed, time))
    }

    pub fn scale(&mut self, scale: f64, time: f64) -> f64 {
        self.scale.as_mut().map_or(scale, |s| s.smooth(scale, time))
    }
}

#[derive(Clone, Debug)]
pub struct SpeedProcessor {
    pub distance: Distance,
    lp_norm: f64,
    pub x: AxisSmoothing,
    pub y: AxisSmoothing,
}

impl SpeedProcessor {
    pub fn new(args: &SpeedArgs) -> Self {
        let distance = if !args.whole {
            Distance::Separate
        } else if args.lp_norm >= MAX_LP_NORM || args.lp_norm <= 0.0 {
            Distance::Max
        } else if args.lp_norm != 2.0 {
            Distance::Lp
        } else {
            Distance::Euclidean
        };
        Self { distance, lp_norm: args.lp_norm, x: AxisSmoothing::new(args), y: AxisSmoothing::new(args) }
    }

    pub fn whole_speed(&mut self, velocity: Vec2, time: f64) -> f64 {
        let speed = match self.distance {
            Distance::Max => velocity.x.max(velocity.y),
            Distance::Lp => {
                (velocity.x.abs().powf(self.lp_norm) + velocity.y.abs().powf(self.lp_norm)).powf(1.0 / self.lp_norm)
            }
            Distance::Euclidean | Distance::Separate => velocity.length(),
        };
        self.x.input(speed, time)
    }

    pub fn separate_speeds(&mut self, velocity: Vec2, time: f64) -> Vec2 {
        Vec2::new(self.x.input(velocity.x, time), self.y.input(velocity.y, time))
    }
}
