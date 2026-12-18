use glam::IVec2;
use mousecurve_core::accel::{AccelArgs, DeviceTiming, Mode, Pipeline, Profile, SpeedArgs, Vec2};

fn classic() -> AccelArgs {
    AccelArgs { mode: Mode::Classic, gain: false, acceleration: 0.1, cap: Vec2::ZERO, ..AccelArgs::default() }
}

fn moved(profile: &Profile, timing: &DeviceTiming, counts: [i32; 2]) -> IVec2 {
    Pipeline::new(profile, timing).process(IVec2::from(counts), 1.0).counts
}

fn assert_near(actual: IVec2, expected: [i32; 2]) {
    let expected = IVec2::from(expected);
    assert!((actual - expected).abs().max_element() <= 1, "expected {expected}, got {actual}");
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
    assert_near(moved(&profile, &DeviceTiming::default(), [1000, 0]), [0, 1000]);
}

#[test]
fn snapping_moves_near_horizontal_motion_onto_the_axis() {
    let profile = Profile { snap_degrees: 10.0, ..Profile::default() };
    assert_near(moved(&profile, &DeviceTiming::default(), [1000, 100]), [1005, 0]);
}

#[test]
fn ratios_apply_per_direction() {
    let profile = Profile { yx_ratio: 2.0, lr_ratio: 0.5, ud_ratio: 3.0, ..Profile::default() };
    assert_near(moved(&profile, &DeviceTiming::default(), [40, 10]), [40, 20]);
    assert_near(moved(&profile, &DeviceTiming::default(), [-40, -10]), [-20, -60]);
}

#[test]
fn sensitivity_scales_motion() {
    let profile = Profile { sensitivity: 1.5, ..Profile::default() };
    assert_near(moved(&profile, &DeviceTiming::default(), [20, -40]), [30, -60]);
}

#[test]
fn whole_mode_uses_the_combined_speed() {
    let profile = Profile { accel_x: classic(), ..Profile::default() };
    assert_near(moved(&profile, &DeviceTiming::default(), [6, 8]), [12, 16]);
}

#[test]
fn component_mode_uses_each_axis_curve() {
    let profile = Profile {
        accel_x: classic(),
        accel_y: AccelArgs::default(),
        speed: SpeedArgs { whole: false, ..SpeedArgs::default() },
        ..Profile::default()
    };
    assert_near(moved(&profile, &DeviceTiming::default(), [10, 10]), [20, 10]);
}

#[test]
fn input_dpi_normalizes_speed() {
    let profile = Profile { accel_x: classic(), ..Profile::default() };
    let timing = DeviceTiming { dpi: 2000, ..DeviceTiming::default() };
    assert_near(moved(&profile, &timing, [20, 0]), [20, 0]);
}

#[test]
fn fractional_output_carries_over() {
    let profile = Profile { sensitivity: 0.5, ..Profile::default() };
    let mut pipeline = Pipeline::new(&profile, &DeviceTiming::default());
    let outputs: Vec<_> = (0..4).map(|_| pipeline.process(IVec2::new(1, 0), 1.0).counts.x).collect();
    assert_eq!(outputs, vec![0, 1, 0, 1]);
}

#[test]
fn locked_timing_ignores_measured_time() {
    let timing = DeviceTiming { polling_rate: 1000, lock_to_polling_rate: true, ..DeviceTiming::default() };
    let mut pipeline = Pipeline::new(&Profile::default(), &timing);
    assert_eq!(pipeline.process(IVec2::new(1, 0), 7.0).input_speed, 1.0);
    assert_eq!(pipeline.process(IVec2::new(1, 0), 0.01).input_speed, 1.0);
}

#[test]
fn measured_time_is_clamped() {
    let timing = DeviceTiming { polling_rate: 500, ..DeviceTiming::default() };
    let mut pipeline = Pipeline::new(&Profile::default(), &timing);
    assert_eq!(pipeline.process(IVec2::new(1, 0), 0.5).input_speed, 0.5);
    assert_eq!(pipeline.process(IVec2::new(1, 0), 500.0).input_speed, 0.01);
}

#[test]
fn motion_reports_input_speed() {
    let profile = Profile { accel_x: classic(), ..Profile::default() };
    let mut pipeline = Pipeline::new(&profile, &DeviceTiming::default());
    let motion = pipeline.process(IVec2::new(10, 0), 2.0);
    assert!((motion.input_speed - 5.0).abs() < 1e-9);
    assert_eq!(motion.counts, IVec2::new(15, 0));
}
