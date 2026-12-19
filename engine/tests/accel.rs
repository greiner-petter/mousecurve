use glam::IVec2;
use mousecurve_core::accel::{
    AccelArgs, CapMode, DeviceTiming, Mode, Pipeline, Profile, SpeedArgs, Vec2, validate_profile,
};
use mousecurve_core::engine::Params;

unsafe extern "C" {
    fn mousecurve_accelerate(
        params: *const Params,
        state: *mut State,
        dx: i32,
        dy: i32,
        elapsed_ns: u64,
        x: *mut i64,
        y: *mut i64,
    ) -> u64;
    fn mousecurve_take(value_q16: i64, carry_q16: *mut i64, minimum: i32, maximum: i32) -> i32;
}

const FIELD_LIMIT: i32 = 32767;
const REPORTS: usize = 4000;

/// accel.h's accel_state: a total and a trend for each of two averages, three filters and two axes.
type State = [i64; 24];

struct Kernel {
    params: Params,
    state: State,
    carry: [i64; 2],
}

impl Kernel {
    fn process(&mut self, counts: IVec2, elapsed_ms: f64) -> (IVec2, f64) {
        let (mut x, mut y) = (0, 0);
        // SAFETY: params and state outlive the call, state has accel_state's size and layout, and the call writes
        // one i64 through each of x and y.
        let speed = unsafe {
            mousecurve_accelerate(
                &self.params,
                &mut self.state,
                counts.x,
                counts.y,
                (elapsed_ms * 1e6) as u64,
                &mut x,
                &mut y,
            )
        };
        let [carry_x, carry_y] = &mut self.carry;
        // SAFETY: each carry is a valid i64 the call reads and writes.
        let output = unsafe {
            IVec2::new(
                mousecurve_take(x, carry_x, -FIELD_LIMIT, FIELD_LIMIT),
                mousecurve_take(y, carry_y, -FIELD_LIMIT, FIELD_LIMIT),
            )
        };
        (output, speed as f64 / 65_536.0)
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn range(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low + 1) as u64) as i32
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn curve(mode: Mode, change: impl FnOnce(&mut AccelArgs)) -> AccelArgs {
    let mut args = AccelArgs { mode, ..AccelArgs::default() };
    change(&mut args);
    args
}

fn with(change: impl FnOnce(&mut Profile)) -> Profile {
    let mut profile = Profile::default();
    change(&mut profile);
    profile
}

fn profiles() -> Vec<(&'static str, Profile, DeviceTiming)> {
    let steep = curve(Mode::Classic, |a| {
        a.acceleration = 0.3;
        a.cap = Vec2::new(15.0, 6.0);
    });
    let timing = DeviceTiming::default();
    vec![
        ("flat", Profile::default(), timing.clone()),
        ("classic", with(|p| p.accel_x = steep.clone()), timing.clone()),
        ("classic without gain", with(|p| p.accel_x = curve(Mode::Classic, |a| a.gain = false)), timing.clone()),
        (
            "motivity",
            with(|p| {
                p.accel_x = curve(Mode::Motivity, |a| {
                    a.motivity = 1.3;
                    a.cap_mode = CapMode::Output;
                })
            }),
            timing.clone(),
        ),
        ("natural", with(|p| p.accel_x = curve(Mode::Natural, |a| a.limit = 2.0)), timing.clone()),
        ("power", with(|p| p.accel_x = curve(Mode::Power, |a| a.exponent_power = 0.2)), timing.clone()),
        ("synchronous", with(|p| p.accel_x = curve(Mode::Synchronous, |_| {})), timing.clone()),
        (
            "jump",
            with(|p| {
                p.accel_x = curve(Mode::Jump, |a| {
                    a.gain = false;
                    a.cap = Vec2::new(8.0, 2.0);
                })
            }),
            timing.clone(),
        ),
        (
            "lookup",
            with(|p| p.accel_x = curve(Mode::Lookup, |a| a.lookup_points = vec![[1.0, 1.0], [10.0, 2.0], [40.0, 2.5]])),
            timing.clone(),
        ),
        (
            "rotation and snapping",
            with(|p| {
                p.accel_x = steep.clone();
                p.rotation_degrees = 7.0;
                p.snap_degrees = 10.0;
            }),
            timing.clone(),
        ),
        (
            "per axis with ratios",
            with(|p| {
                p.speed.whole = false;
                p.accel_x = steep.clone();
                p.accel_y = curve(Mode::Power, |a| a.exponent_power = 0.3);
                p.yx_ratio = 1.3;
                p.lr_ratio = 0.8;
                p.ud_ratio = 1.2;
            }),
            timing.clone(),
        ),
        (
            "domain and range weights",
            with(|p| {
                p.accel_x = steep.clone();
                p.domain_weights = Vec2::new(2.0, 0.5);
                p.range_weights = Vec2::new(1.0, 0.5);
            }),
            timing.clone(),
        ),
        (
            "sum of axes",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 1.0;
            }),
            timing.clone(),
        ),
        (
            "faster axis",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 16.0;
            }),
            timing.clone(),
        ),
        (
            "Lp norm 3",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 3.0;
            }),
            timing.clone(),
        ),
        (
            "Lp norm 1.5",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 1.5;
            }),
            timing.clone(),
        ),
        (
            "smoothing",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed = SpeedArgs {
                    input_smooth_halflife: 2.0,
                    scale_smooth_halflife: 1.0,
                    output_smooth_halflife: 3.0,
                    ..SpeedArgs::default()
                };
            }),
            timing.clone(),
        ),
        (
            "smoothing per axis",
            with(|p| {
                p.accel_x = steep.clone();
                p.accel_y = curve(Mode::Power, |a| a.exponent_power = 0.3);
                p.speed = SpeedArgs {
                    whole: false,
                    input_smooth_halflife: 5.0,
                    scale_smooth_halflife: 0.5,
                    output_smooth_halflife: 1.0,
                    ..SpeedArgs::default()
                };
            }),
            timing.clone(),
        ),
        (
            "speed limits",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed_min = 2.0;
                p.speed_max = 20.0;
            }),
            timing.clone(),
        ),
        (
            "dpi and polling rate",
            with(|p| {
                p.accel_x = steep.clone();
                p.sensitivity = 1.5;
            }),
            DeviceTiming { dpi: 1600, polling_rate: 1000, ..DeviceTiming::default() },
        ),
    ]
}

#[test]
fn kernel_math_matches_the_pipeline() {
    for (name, profile, timing) in profiles() {
        validate_profile(&profile).unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut pipeline = Pipeline::new(&profile, &timing);
        let mut kernel = Kernel { params: Params::new(&profile, &timing, true), state: [0; 24], carry: [0; 2] };
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let (mut expected, mut actual, mut magnitude) = (IVec2::ZERO, IVec2::ZERO, 0i64);
        for _ in 0..REPORTS {
            let reach = [2, 10, 60, 300][random.range(0, 3) as usize];
            let counts = IVec2::new(random.range(-reach, reach), random.range(-reach, reach));
            if counts == IVec2::ZERO {
                continue;
            }
            let elapsed_ms = 0.5 + 3.5 * random.unit();
            let motion = pipeline.process(counts, elapsed_ms);
            let (output, speed) = kernel.process(counts, elapsed_ms);
            assert!(
                (speed - motion.input_speed).abs() <= 1e-3 * motion.input_speed + 1e-3,
                "{name}: speed {speed} instead of {}",
                motion.input_speed
            );
            expected += motion.counts;
            actual += output;
            magnitude += i64::from(motion.counts.abs().element_sum());
        }
        let tolerance = 4.0 + 1e-4 * magnitude as f64;
        let difference = (actual - expected).abs().max_element();
        assert!(
            f64::from(difference) <= tolerance,
            "{name}: moved {actual} instead of {expected} (off by {difference}, allowed {tolerance:.0})"
        );
    }
}
