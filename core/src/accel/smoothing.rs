use crate::accel::SpeedArgs;

pub(crate) const INPUT_TREND_HALFLIFE: f64 = 1.25;
pub(crate) const OUTPUT_TREND_HALFLIFE: f64 = 0.7;
const TREND_DAMPENING: f64 = 0.75;

pub(crate) fn coefficients(halflife: f64) -> (f64, f64) {
    let window = 0.5f64.powf(halflife.recip());
    (window, 1.0 - (1.0 - window).sqrt())
}

fn step(coefficient: f64, time: f64) -> f64 {
    1.0 - coefficient.powf(time)
}

struct Average {
    coefficient: f64,
    trend_coefficient: f64,
    total: f64,
    trend: f64,
}

impl Average {
    fn new(coefficient: f64, trend_coefficient: f64) -> Self {
        Self { coefficient, trend_coefficient, total: 0.0, trend: 0.0 }
    }

    fn update(&mut self, value: f64, time: f64) -> f64 {
        let previous = self.total;
        self.trend *= TREND_DAMPENING;
        self.total += self.trend * time;
        self.total += step(self.coefficient, time) * (value - self.total);
        self.total = self.total.max(0.0);
        let new_trend = if time > 0.0 { (self.total - previous) / time } else { 0.0 };
        self.trend += step(self.trend_coefficient, time) * (new_trend - self.trend);
        self.total
    }
}

pub struct Filter(Option<[Average; 2]>);

impl Filter {
    fn new(halflife: f64, trend_halflife: Option<f64>) -> Self {
        Filter((halflife > 0.0).then(|| {
            let (window, cutoff) = coefficients(halflife);
            // A trend coefficient of 1 keeps the trend at 0.
            let (window_trend, cutoff_trend) = trend_halflife.map_or((1.0, 1.0), coefficients);
            [Average::new(window, window_trend), Average::new(cutoff, cutoff_trend)]
        }))
    }

    pub fn smooth(&mut self, value: f64, time: f64) -> f64 {
        match &mut self.0 {
            Some([window, cutoff]) => window.update(value, time).min(cutoff.update(value, time)),
            None => value,
        }
    }
}

pub struct Smoothing {
    pub input: Filter,
    pub scale: Filter,
    pub output: Filter,
}

impl Smoothing {
    pub fn new(args: &SpeedArgs) -> Self {
        Self {
            input: Filter::new(args.input_smooth_halflife, Some(INPUT_TREND_HALFLIFE)),
            scale: Filter::new(args.scale_smooth_halflife, None),
            output: Filter::new(args.output_smooth_halflife, Some(OUTPUT_TREND_HALFLIFE)),
        }
    }
}
