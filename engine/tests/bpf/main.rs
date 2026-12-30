mod kernel;
mod random;
mod reference;

use glam::IVec2;
use kernel::{Kernel, Report};
use mousecurve_core::accel::{AccelArgs, Mode, Profile, SpeedArgs, Vec2};
use mousecurve_core::config::MouseSettings;
use random::Random;
use reference::Reference;

const SETUPS: usize = 1000;
const REPORTS: usize = 300;

#[test]
fn random_setups_move_like_the_reference() {
    let mut random = Random::new();
    for setup in 0..SETUPS {
        let (profile, mouse, report) = (random.profile(), random.mouse(), random.report());
        let mut kernel = Kernel::new(&profile, &mouse, report);
        let mut reference = Reference::new(&profile, &mouse, report.limit());
        let (mut moved, mut expected, mut distance) = (IVec2::ZERO, IVec2::ZERO, 0.0);
        for _ in 0..REPORTS {
            let counts = random.counts(mouse.dpi, report.limit());
            let elapsed_ms = random.elapsed_ms();
            let (output, speed) = kernel.process(counts, elapsed_ms);
            let (expected_output, expected_speed) = reference.process(counts, elapsed_ms);
            moved += output;
            expected += expected_output;
            distance += expected_output.as_dvec2().length();
            let context =
                || format!("setup {setup}: {counts} after {elapsed_ms} ms\n{mouse:?}\n{report:?}\n{profile:#?}");
            assert!(
                (speed - expected_speed).abs() <= 3e-4 * expected_speed + 1e-3 + counts.as_dvec2().length() / 65_536.0,
                "speed {speed} instead of {expected_speed} in {}",
                context()
            );
            assert!(
                (moved - expected).as_dvec2().length() <= 10.0 + 1e-2 * distance,
                "moved {moved} instead of {expected} in {}",
                context()
            );
        }
    }
}

#[test]
fn directions_and_carrying_follow_known_answers() {
    let base = Profile::default;
    let wide = Report { bit: 8, size: 16 };
    let narrow = Report { bit: 8, size: 8 };
    let cases = [
        (base(), wide, vec![([120, -45], 1.0, [120, -45])]),
        (Profile { sensitivity: 0.0, ..base() }, wide, vec![([1000, -1000], 1.0, [0, 0])]),
        (Profile { lr_ratio: -1.0, ud_ratio: 0.0, ..base() }, wide, vec![([-40, -10], 1.0, [40, 0])]),
        (
            Profile {
                accel_x: AccelArgs {
                    mode: Mode::Lookup,
                    gain: false,
                    lookup_points: vec![[1.0, 2.0]],
                    ..AccelArgs::default()
                },
                range_weights: Vec2::new(-1.0, 1.0),
                ..base()
            },
            wide,
            vec![([100, 0], 1.0, [0, 0]), ([0, 100], 1.0, [0, 200]), ([100, 100], 1.0, [100, 100])],
        ),
        (Profile { speed_min: 5.0, ..base() }, wide, vec![([1, 0], 1.0, [5, 0])]),
        (Profile { rotation_degrees: 90.0, ..base() }, wide, vec![([1000, 0], 1.0, [0, 1000])]),
        (Profile { snap_degrees: 10.0, ..base() }, wide, vec![([1000, 100], 1.0, [1005, 0])]),
        (
            Profile { yx_ratio: 2.0, lr_ratio: 0.5, ud_ratio: 3.0, ..base() },
            wide,
            vec![([40, 10], 1.0, [40, 20]), ([-40, -10], 1.0, [-20, -60])],
        ),
        (Profile { sensitivity: 0.5, ..base() }, wide, vec![([1, 0], 500.0, [0, 0]), ([1, 0], 500.0, [1, 0])]),
        (
            Profile { sensitivity: 2.0, speed: SpeedArgs { whole: false, ..SpeedArgs::default() }, ..base() },
            narrow,
            vec![
                ([100, 0], 1.0, [127, 0]),
                ([10, 0], 1.0, [93, 0]),
                ([100, 0], 1.0, [127, 0]),
                ([10, 0], 200.0, [20, 0]),
            ],
        ),
    ];
    for (profile, report, steps) in cases {
        let mouse = MouseSettings::default();
        let mut kernel = Kernel::new(&profile, &mouse, report);
        let mut reference = Reference::new(&profile, &mouse, report.limit());
        for (counts, elapsed_ms, expected) in steps {
            let (counts, expected) = (IVec2::from(counts), IVec2::from(expected));
            for moved in [kernel.process(counts, elapsed_ms).0, reference.process(counts, elapsed_ms).0] {
                assert!((moved - expected).abs().max_element() <= 1, "{moved} instead of {expected}: {profile:?}");
            }
        }
    }
}

#[test]
fn negative_sensitivity_moves_backwards() {
    let constant = |sensitivity| AccelArgs {
        mode: Mode::Lookup,
        gain: false,
        lookup_points: vec![[1.0, sensitivity], [2.0, sensitivity]],
        ..AccelArgs::default()
    };
    for (sensitivity, weight) in [(-0.5, 1.0), (0.5, 3.0)] {
        for scale_smooth_halflife in [0.0, 5.0] {
            let profile = Profile {
                accel_x: constant(sensitivity),
                range_weights: Vec2::splat(weight),
                speed: SpeedArgs { scale_smooth_halflife, ..SpeedArgs::default() },
                ..Profile::default()
            };
            let mut kernel = Kernel::new(&profile, &MouseSettings::default(), Report { bit: 8, size: 16 });
            let moved = (0..100).map(|_| kernel.process(IVec2::new(100, 0), 1.0).0.x).last().unwrap();
            assert!((moved + 50).abs() <= 1, "{moved}: {profile:?}");
        }
    }
}

#[test]
fn a_direction_without_movement_stays_still() {
    for whole in [true, false] {
        let speed = SpeedArgs { whole, output_smooth_halflife: 5.0, ..SpeedArgs::default() };
        let profile = Profile { speed, ..Profile::default() };
        let mut kernel = Kernel::new(&profile, &MouseSettings::default(), Report { bit: 8, size: 16 });
        for _ in 0..30 {
            kernel.process(IVec2::new(0, -20), 1.0);
        }
        for _ in 0..30 {
            assert_eq!(kernel.process(IVec2::new(20, 0), 1.0).0.y, 0, "whole: {whole}");
        }
    }
}

#[test]
fn smoothing_passes_steadily_through_zero() {
    let crossing = AccelArgs {
        mode: Mode::Lookup,
        gain: false,
        lookup_points: vec![[100.0, 1.0], [200.0, -1.0]],
        ..AccelArgs::default()
    };
    let speed = SpeedArgs { output_smooth_halflife: 5.0, ..SpeedArgs::default() };
    let profile = Profile { accel_x: crossing, speed, ..Profile::default() };
    let mut kernel = Kernel::new(&profile, &MouseSettings::default(), Report { bit: 8, size: 16 });
    let mut moved = (0..30).map(|_| kernel.process(IVec2::new(100, 0), 1.0).0.x).last().unwrap();
    for i in 0..30 {
        let next = kernel.process(IVec2::new(if i % 2 == 0 { 149 } else { 151 }, 0), 1.0).0.x;
        assert!((next - moved).abs() < 40, "{moved} then {next}");
        moved = next;
    }
}
