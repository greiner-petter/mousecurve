use crate::accel::accelerator::Accelerator;
use crate::accel::{AccelArgs, DeviceTiming, Mode, Pipeline, Profile, SpeedArgs, Vec2};
use glam::IVec2;

fn assert_close(actual: Vec2, expected: Vec2) {
    assert!(
        (actual.x - expected.x).abs() < 1e-9 && (actual.y - expected.y).abs() < 1e-9,
        "expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn default_profile_passes_motion_through() {
    let mut pipeline = Pipeline::new(&Profile::default(), &DeviceTiming::default());
    for counts in [IVec2::new(1, 0), IVec2::new(-7, 3), IVec2::new(120, -45)] {
        assert_eq!(pipeline.process(counts, 1.0).counts, counts);
    }
}

#[test]
fn rotation_turns_motion() {
    let profile = Profile { rotation_degrees: 90.0, ..Profile::default() };
    let output = Accelerator::new(&profile).apply(Vec2::new(10.0, 0.0), 1.0, 1.0);
    assert_close(output, Vec2::new(0.0, 10.0));
}

#[test]
fn snapping_moves_near_horizontal_motion_onto_the_axis() {
    let profile = Profile { snap_degrees: 10.0, ..Profile::default() };
    let output = Accelerator::new(&profile).apply(Vec2::new(10.0, 1.0), 1.0, 1.0);
    assert_close(output, Vec2::new(101f64.sqrt(), 0.0));
}

#[test]
fn ratios_apply_per_direction() {
    let profile = Profile { yx_ratio: 2.0, lr_ratio: 0.5, ud_ratio: 3.0, ..Profile::default() };
    let mut accelerator = Accelerator::new(&profile);
    assert_close(accelerator.apply(Vec2::new(4.0, 1.0), 1.0, 1.0), Vec2::new(4.0, 2.0));
    assert_close(accelerator.apply(Vec2::new(-4.0, -1.0), 1.0, 1.0), Vec2::new(-2.0, -6.0));
}

#[test]
fn output_dpi_scales_motion() {
    let profile = Profile { output_dpi: 1500.0, ..Profile::default() };
    let output = Accelerator::new(&profile).apply(Vec2::new(2.0, -4.0), 1.0, 1.0);
    assert_close(output, Vec2::new(3.0, -6.0));
}

#[test]
fn whole_mode_uses_the_combined_speed() {
    let classic = AccelArgs {
        mode: Mode::Classic,
        gain: false,
        acceleration: 0.1,
        cap: Vec2::new(0.0, 0.0),
        ..AccelArgs::default()
    };
    let profile = Profile { accel_x: classic, ..Profile::default() };
    let output = Accelerator::new(&profile).apply(Vec2::new(3.0, 4.0), 1.0, 1.0);
    assert_close(output, Vec2::new(3.0 * 1.5, 4.0 * 1.5));
}

#[test]
fn component_mode_uses_each_axis_curve() {
    let classic = AccelArgs {
        mode: Mode::Classic,
        gain: false,
        acceleration: 0.1,
        cap: Vec2::new(0.0, 0.0),
        ..AccelArgs::default()
    };
    let profile = Profile {
        accel_x: classic,
        accel_y: AccelArgs::default(),
        speed: SpeedArgs { whole: false, ..SpeedArgs::default() },
        ..Profile::default()
    };
    let output = Accelerator::new(&profile).apply(Vec2::new(10.0, 10.0), 1.0, 1.0);
    assert_close(output, Vec2::new(20.0, 10.0));
}

#[test]
fn input_dpi_normalizes_speed() {
    let classic = AccelArgs {
        mode: Mode::Classic,
        gain: false,
        acceleration: 0.1,
        cap: Vec2::new(0.0, 0.0),
        ..AccelArgs::default()
    };
    let profile = Profile { accel_x: classic, ..Profile::default() };
    let mut accelerator = Accelerator::new(&profile);
    let output = accelerator.apply(Vec2::new(10.0, 0.0), 0.5, 1.0);
    assert_close(output, Vec2::new(10.0 * 1.5 * 0.5, 0.0));
}

#[test]
fn fractional_output_carries_over() {
    let profile = Profile { output_dpi: 500.0, ..Profile::default() };
    let mut pipeline = Pipeline::new(&profile, &DeviceTiming::default());
    let outputs: Vec<_> = (0..4).map(|_| pipeline.process(IVec2::new(1, 0), 1.0).counts.x).collect();
    assert_eq!(outputs, vec![0, 1, 0, 1]);
}

#[test]
fn locked_timing_ignores_measured_time() {
    let timing = DeviceTiming { polling_rate: 1000, lock_to_polling_rate: true, ..DeviceTiming::default() };
    let pipeline = Pipeline::new(&Profile::default(), &timing);
    assert_eq!(pipeline.report_time(7.0), 1.0);
    assert_eq!(pipeline.report_time(0.01), 1.0);
}

#[test]
fn measured_time_is_clamped() {
    let timing = DeviceTiming { polling_rate: 500, ..DeviceTiming::default() };
    let pipeline = Pipeline::new(&Profile::default(), &timing);
    assert_eq!(pipeline.report_time(0.5), 2.0);
    assert_eq!(pipeline.report_time(500.0), 100.0);
}

#[test]
fn motion_reports_curve_speeds() {
    let classic = AccelArgs {
        mode: Mode::Classic,
        gain: false,
        acceleration: 0.1,
        cap: Vec2::new(0.0, 0.0),
        ..AccelArgs::default()
    };
    let profile = Profile { accel_x: classic, ..Profile::default() };
    let mut pipeline = Pipeline::new(&profile, &DeviceTiming::default());
    let motion = pipeline.process(IVec2::new(10, 0), 2.0);
    assert!((motion.input_speed - 5.0).abs() < 1e-9);
    assert!((motion.output_speed - 7.5).abs() < 1e-9);
    assert_eq!(motion.counts, IVec2::new(15, 0));
}
