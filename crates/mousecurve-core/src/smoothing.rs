fn coefficients(halflife: f64) -> (f64, f64) {
    let window = if halflife > 0.0 { 0.5f64.powf(1.0 / halflife) } else { 0.0 };
    (window, 1.0 - (1.0 - window).sqrt())
}

fn time_adjusted(coefficient: f64, time: f64) -> f64 {
    1.0 - coefficient.powf(time)
}

#[derive(Clone, Debug, Default)]
pub struct SimpleEma {
    window_coefficient: f64,
    cutoff_coefficient: f64,
    window_total: f64,
    cutoff_total: f64,
}

impl SimpleEma {
    pub fn new(halflife: f64) -> Self {
        let (window_coefficient, cutoff_coefficient) = coefficients(halflife);
        Self { window_coefficient, cutoff_coefficient, ..Self::default() }
    }

    pub fn smooth(&mut self, value: f64, time: f64) -> f64 {
        self.window_total += time_adjusted(self.window_coefficient, time) * (value - self.window_total);
        self.cutoff_total += time_adjusted(self.cutoff_coefficient, time) * (value - self.cutoff_total);
        self.window_total.min(self.cutoff_total)
    }
}

const TREND_DAMPENING: f64 = 0.75;

#[derive(Clone, Debug, Default)]
struct TrendingTotal {
    coefficient: f64,
    trend_coefficient: f64,
    total: f64,
    trend: f64,
}

impl TrendingTotal {
    fn update(&mut self, value: f64, time: f64) {
        let previous = self.total;
        self.trend *= TREND_DAMPENING;
        self.total += self.trend * time;
        self.total += time_adjusted(self.coefficient, time) * (value - self.total);
        self.total = self.total.max(0.0);
        let new_trend = if time > 0.0 { (self.total - previous) / time } else { 0.0 };
        self.trend += time_adjusted(self.trend_coefficient, time) * (new_trend - self.trend);
    }
}

#[derive(Clone, Debug, Default)]
pub struct LinearEma {
    window: TrendingTotal,
    cutoff: TrendingTotal,
}

impl LinearEma {
    pub fn new(halflife: f64, trend_halflife: f64) -> Self {
        let (window, cutoff) = coefficients(halflife);
        let (window_trend, cutoff_trend) = coefficients(trend_halflife);
        Self {
            window: TrendingTotal { coefficient: window, trend_coefficient: window_trend, ..TrendingTotal::default() },
            cutoff: TrendingTotal { coefficient: cutoff, trend_coefficient: cutoff_trend, ..TrendingTotal::default() },
        }
    }

    pub fn smooth(&mut self, value: f64, time: f64) -> f64 {
        self.window.update(value, time);
        self.cutoff.update(value, time);
        self.window.total.min(self.cutoff.total)
    }
}
