mod behavior;
mod reference;
mod smoothing;

use glam::IVec2;
use mousecurve_core::accel::{AccelArgs, CapMode, Mode, Profile, SpeedArgs, Vec2, validate_profile};
use mousecurve_core::config::MouseSettings;
use mousecurve_core::engine::{MouseId, MouseParams, Params, Stats};
use reference::Pipeline;

unsafe extern "C" {
    static mousecurve_sizes: [u64; 5];
    fn mousecurve_accelerate(
        params: *const Params,
        mouse: *const MouseParams,
        state: *mut State,
        dx: i32,
        dy: i32,
        elapsed_ns: u64,
        x: *mut i64,
        y: *mut i64,
    ) -> u64;
    fn mousecurve_take(value_q16: i64, carry_q16: *mut i64, minimum: i32, maximum: i32) -> i32;
    fn mousecurve_rested(carry_q16: i64, elapsed_ns: u64) -> i64;
}

const FIELD_LIMIT: i32 = 32767;
const REPORTS: usize = 4000;

/// accel.h's accel_state: a total and a trend for each of two averages, three filters and two axes.
type State = [i64; 24];

struct Kernel {
    params: Params,
    mouse: MouseParams,
    limit: i32,
    state: State,
    carry: [i64; 2],
}

impl Kernel {
    fn new(profile: &Profile, mouse: &MouseSettings) -> Self {
        Self {
            params: Params::new(profile, true),
            mouse: mouse.into(),
            limit: FIELD_LIMIT,
            state: [0; 24],
            carry: [0; 2],
        }
    }

    fn process(&mut self, counts: IVec2, elapsed_ms: f64) -> (IVec2, f64) {
        let elapsed_ns = (elapsed_ms * 1e6) as u64;
        let (mut x, mut y) = (0, 0);
        // SAFETY: params, mouse and state outlive the call, state has accel_state's size and layout, and the call writes
        // one i64 through each of x and y.
        let speed = unsafe {
            mousecurve_accelerate(
                &self.params,
                &self.mouse,
                &mut self.state,
                counts.x,
                counts.y,
                elapsed_ns,
                &mut x,
                &mut y,
            )
        };
        // SAFETY: it only computes a number.
        self.carry = self.carry.map(|carry| unsafe { mousecurve_rested(carry, elapsed_ns) });
        let limit = self.limit;
        let [carry_x, carry_y] = &mut self.carry;
        // SAFETY: each carry is a valid i64 the call reads and writes.
        let output = unsafe {
            IVec2::new(mousecurve_take(x, carry_x, -limit, limit), mousecurve_take(y, carry_y, -limit, limit))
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

fn profiles() -> Vec<(&'static str, Profile, MouseSettings)> {
    let steep = curve(Mode::Classic, |a| {
        a.acceleration = 0.3;
        a.cap = Vec2::new(15.0, 6.0);
    });
    let mouse = MouseSettings::default();
    vec![
        ("flat", Profile::default(), mouse.clone()),
        ("classic", with(|p| p.accel_x = steep.clone()), mouse.clone()),
        ("classic without gain", with(|p| p.accel_x = curve(Mode::Classic, |a| a.gain = false)), mouse.clone()),
        (
            "motivity",
            with(|p| {
                p.accel_x = curve(Mode::Motivity, |a| {
                    a.motivity = 1.3;
                    a.cap_mode = CapMode::Output;
                })
            }),
            mouse.clone(),
        ),
        ("natural", with(|p| p.accel_x = curve(Mode::Natural, |a| a.limit = 2.0)), mouse.clone()),
        ("power", with(|p| p.accel_x = curve(Mode::Power, |a| a.exponent_power = 0.2)), mouse.clone()),
        ("synchronous", with(|p| p.accel_x = curve(Mode::Synchronous, |_| {})), mouse.clone()),
        (
            "jump",
            with(|p| {
                p.accel_x = curve(Mode::Jump, |a| {
                    a.gain = false;
                    a.cap = Vec2::new(8.0, 2.0);
                })
            }),
            mouse.clone(),
        ),
        (
            "lookup",
            with(|p| p.accel_x = curve(Mode::Lookup, |a| a.lookup_points = vec![[1.0, 1.0], [10.0, 2.0], [40.0, 2.5]])),
            mouse.clone(),
        ),
        (
            "rotation and snapping",
            with(|p| {
                p.accel_x = steep.clone();
                p.rotation_degrees = 7.0;
                p.snap_degrees = 10.0;
            }),
            mouse.clone(),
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
            mouse.clone(),
        ),
        (
            "domain and range weights",
            with(|p| {
                p.accel_x = steep.clone();
                p.domain_weights = Vec2::new(2.0, 0.5);
                p.range_weights = Vec2::new(1.0, 0.5);
            }),
            mouse.clone(),
        ),
        (
            "sum of axes",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 1.0;
            }),
            mouse.clone(),
        ),
        (
            "faster axis",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 16.0;
            }),
            mouse.clone(),
        ),
        (
            "Lp norm 3",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 3.0;
            }),
            mouse.clone(),
        ),
        (
            "Lp norm 1.5",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed.lp_norm = 1.5;
            }),
            mouse.clone(),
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
            mouse.clone(),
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
            mouse.clone(),
        ),
        (
            "speed limits",
            with(|p| {
                p.accel_x = steep.clone();
                p.speed_min = 2.0;
                p.speed_max = 20.0;
            }),
            mouse.clone(),
        ),
        (
            "dpi and polling rate",
            with(|p| {
                p.accel_x = steep.clone();
                p.sensitivity = 1.5;
            }),
            MouseSettings { dpi: 1600, polling_rate: 1000, ..MouseSettings::default() },
        ),
    ]
}

#[test]
fn both_sides_agree_on_sizes() {
    let sizes =
        [size_of::<Params>(), size_of::<MouseId>(), size_of::<MouseParams>(), size_of::<Stats>(), size_of::<State>()];
    // SAFETY: host.c defines five 64-bit numbers and never changes them.
    assert_eq!(sizes.map(|size| size as u64), unsafe { mousecurve_sizes });
}

#[test]
fn kernel_math_matches_the_pipeline() {
    for (name, profile, mouse) in profiles() {
        validate_profile(&profile).unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut pipeline = Pipeline::new(&profile, &mouse);
        let mut kernel = Kernel::new(&profile, &mouse);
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
