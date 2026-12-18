//! Smoothing over time, as Raw Accel does it.
//!
//! Each filter runs two exponential moving averages, a slow "window" and a
//! faster "cutoff", and reports the smaller. A rising value is followed
//! slowly, so a jolt is smoothed away, while a falling value is followed
//! quickly, so the cursor stops when the hand does.

use crate::accel::SpeedArgs;

/// Half-lives (ms) of the trend the linear filters follow.
const INPUT_TREND_HALFLIFE: f64 = 1.25;
const OUTPUT_TREND_HALFLIFE: f64 = 0.7;
const TREND_DAMPENING: f64 = 0.75;

/// The per-millisecond decay of the window and the cutoff average for a
/// half-life in milliseconds.
fn coefficients(halflife: f64) -> (f64, f64) {
    let window = 0.5f64.powf(halflife.recip());
    (window, 1.0 - (1.0 - window).sqrt())
}

/// How far an average moves toward a new value after `time` ms.
fn step(coefficient: f64, time: f64) -> f64 {
    1.0 - coefficient.powf(time)
}

/// Exponential moving averages of a value.
#[derive(Debug)]
struct SimpleEma {
    window_coefficient: f64,
    cutoff_coefficient: f64,
    window: f64,
    cutoff: f64,
}

impl SimpleEma {
    fn new(halflife: f64) -> Self {
        let (window_coefficient, cutoff_coefficient) = coefficients(halflife);
        Self { window_coefficient, cutoff_coefficient, window: 0.0, cutoff: 0.0 }
    }

    fn smooth(&mut self, value: f64, time: f64) -> f64 {
        self.window += step(self.window_coefficient, time) * (value - self.window);
        self.cutoff += step(self.cutoff_coefficient, time) * (value - self.cutoff);
        self.window.min(self.cutoff)
    }
}

/// An average that also follows the value's trend, so it lags less behind a
/// steadily changing value.
#[derive(Debug)]
struct TrendingAverage {
    coefficient: f64,
    trend_coefficient: f64,
    total: f64,
    trend: f64,
}

impl TrendingAverage {
    fn update(&mut self, value: f64, time: f64) {
        let previous = self.total;
        self.trend *= TREND_DAMPENING;
        self.total += self.trend * time;
        self.total += step(self.coefficient, time) * (value - self.total);
        self.total = self.total.max(0.0);
        let new_trend = if time > 0.0 { (self.total - previous) / time } else { 0.0 };
        self.trend += step(self.trend_coefficient, time) * (new_trend - self.trend);
    }
}

/// Exponential moving averages of a value that follow its trend.
#[derive(Debug)]
struct LinearEma {
    window: TrendingAverage,
    cutoff: TrendingAverage,
}

impl LinearEma {
    fn new(halflife: f64, trend_halflife: f64) -> Self {
        let (window, cutoff) = coefficients(halflife);
        let (window_trend, cutoff_trend) = coefficients(trend_halflife);
        let average =
            |coefficient, trend_coefficient| TrendingAverage { coefficient, trend_coefficient, total: 0.0, trend: 0.0 };
        Self { window: average(window, window_trend), cutoff: average(cutoff, cutoff_trend) }
    }

    fn smooth(&mut self, value: f64, time: f64) -> f64 {
        self.window.update(value, time);
        self.cutoff.update(value, time);
        self.window.total.min(self.cutoff.total)
    }
}

/// The smoothing of one axis: of the speed going into the curve, of the
/// sensitivity coming out, and of the final output speed. A half-life of 0
/// turns that filter off.
#[derive(Debug)]
pub struct Smoothing {
    input: Option<LinearEma>,
    scale: Option<SimpleEma>,
    output: Option<LinearEma>,
}

impl Smoothing {
    pub fn new(args: &SpeedArgs) -> Self {
        let on = |halflife: f64| (halflife > 0.0).then_some(halflife);
        Self {
            input: on(args.input_smooth_halflife).map(|h| LinearEma::new(h, INPUT_TREND_HALFLIFE)),
            scale: on(args.scale_smooth_halflife).map(SimpleEma::new),
            output: on(args.output_smooth_halflife).map(|h| LinearEma::new(h, OUTPUT_TREND_HALFLIFE)),
        }
    }

    pub fn input(&mut self, speed: f64, time: f64) -> f64 {
        self.input.as_mut().map_or(speed, |filter| filter.smooth(speed, time))
    }

    pub fn scale(&mut self, scale: f64, time: f64) -> f64 {
        self.scale.as_mut().map_or(scale, |filter| filter.smooth(scale, time))
    }

    pub fn output(&mut self, speed: f64, time: f64) -> f64 {
        self.output.as_mut().map_or(speed, |filter| filter.smooth(speed, time))
    }
}
