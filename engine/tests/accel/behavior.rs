use crate::Kernel;
use glam::IVec2;
use mousecurve_core::accel::{AccelArgs, Mode, Profile, SpeedArgs, Vec2};
use mousecurve_core::config::MouseSettings;

fn classic() -> AccelArgs {
    AccelArgs { mode: Mode::Classic, gain: false, acceleration: 0.1, cap: Vec2::ZERO, ..AccelArgs::default() }
}

fn moved(profile: &Profile, mouse: &MouseSettings, counts: [i32; 2]) -> IVec2 {
    Kernel::new(profile, mouse).process(IVec2::from(counts), 1.0).0
}

fn assert_near(actual: IVec2, expected: [i32; 2]) {
    let expected = IVec2::from(expected);
    assert!((actual - expected).abs().max_element() <= 1, "expected {expected}, got {actual}");
}

#[test]
fn default_profile_passes_motion_through() {
    let mut kernel = Kernel::new(&Profile::default(), &MouseSettings::default());
    for counts in [IVec2::new(1, 0), IVec2::new(-7, 3), IVec2::new(120, -45)] {
        assert_eq!(kernel.process(counts, 1.0).0, counts);
    }
}

#[test]
fn rotation_turns_motion() {
    let profile = Profile { rotation_degrees: 90.0, ..Profile::default() };
    assert_near(moved(&profile, &MouseSettings::default(), [1000, 0]), [0, 1000]);
}

#[test]
fn snapping_moves_near_horizontal_motion_onto_the_axis() {
    let profile = Profile { snap_degrees: 10.0, ..Profile::default() };
    assert_near(moved(&profile, &MouseSettings::default(), [1000, 100]), [1005, 0]);
}

#[test]
fn ratios_apply_per_direction() {
    let profile = Profile { yx_ratio: 2.0, lr_ratio: 0.5, ud_ratio: 3.0, ..Profile::default() };
    assert_near(moved(&profile, &MouseSettings::default(), [40, 10]), [40, 20]);
    assert_near(moved(&profile, &MouseSettings::default(), [-40, -10]), [-20, -60]);
}

#[test]
fn sensitivity_scales_motion() {
    let profile = Profile { sensitivity: 1.5, ..Profile::default() };
    assert_near(moved(&profile, &MouseSettings::default(), [20, -40]), [30, -60]);
}

#[test]
fn whole_mode_uses_the_combined_speed() {
    let profile = Profile { accel_x: classic(), ..Profile::default() };
    assert_near(moved(&profile, &MouseSettings::default(), [6, 8]), [12, 16]);
}

#[test]
fn component_mode_uses_each_axis_curve() {
    let profile = Profile {
        accel_x: classic(),
        accel_y: AccelArgs::default(),
        speed: SpeedArgs { whole: false, ..SpeedArgs::default() },
        ..Profile::default()
    };
    assert_near(moved(&profile, &MouseSettings::default(), [10, 10]), [20, 10]);
}

#[test]
fn input_dpi_normalizes_speed() {
    let profile = Profile { accel_x: classic(), ..Profile::default() };
    let mouse = MouseSettings { dpi: 2000, ..MouseSettings::default() };
    assert_near(moved(&profile, &mouse, [20, 0]), [20, 0]);
}

#[test]
fn fractional_output_carries_over() {
    let profile = Profile { sensitivity: 0.5, ..Profile::default() };
    let mut kernel = Kernel::new(&profile, &MouseSettings::default());
    let outputs: Vec<_> = (0..4).map(|_| kernel.process(IVec2::new(1, 0), 1.0).0.x).collect();
    assert_eq!(outputs, vec![0, 1, 0, 1]);
}

fn speed(kernel: &mut Kernel, elapsed_ms: f64) -> f64 {
    kernel.process(IVec2::new(10, 0), elapsed_ms).1
}

#[test]
fn measured_time_is_clamped() {
    let mouse = MouseSettings { polling_rate: 500, ..MouseSettings::default() };
    let mut kernel = Kernel::new(&Profile::default(), &mouse);
    assert!((speed(&mut kernel, 4.0) - 2.5).abs() < 1e-3);
    assert!((speed(&mut kernel, 0.5) - 5.0).abs() < 1e-3);
    assert!((speed(&mut kernel, 500.0) - 0.1).abs() < 1e-3);
}

#[test]
fn motion_beyond_the_field_moves_with_the_next_report() {
    let profile = Profile { sensitivity: 2.0, ..Profile::default() };
    let mut kernel = Kernel::with_field_size(&profile, &MouseSettings::default(), 8);
    let mut step = |x, elapsed_ms| kernel.process(IVec2::new(x, 0), elapsed_ms).0.x;
    assert_eq!([step(100, 1.0), step(10, 1.0), step(10, 1.0)], [127, 93, 20]);
    assert_eq!([step(-100, 1.0), step(-10, 1.0)], [-127, -93]);
    assert_eq!([step(100, 1.0), step(10, 200.0)], [127, 20], "a pause drops it");
}

#[test]
fn slow_motion_adds_up_across_pauses() {
    let mut kernel = Kernel::new(&Profile { sensitivity: 0.5, ..Profile::default() }, &MouseSettings::default());
    let moved: i32 = (0..10).map(|_| kernel.process(IVec2::new(1, 0), 500.0).0.x).sum();
    assert_eq!(moved, 5);
}

#[test]
fn fields_that_share_a_byte_stay_apart() {
    let profile = Profile { sensitivity: 2.0, ..Profile::default() };
    let mut kernel = Kernel::with_field_size(&profile, &MouseSettings::default(), 12);
    assert_eq!(kernel.process(IVec2::new(-300, 45), 1.0).0, IVec2::new(-600, 90));
}

#[test]
fn an_absurd_polling_rate_does_not_overflow_the_speed() {
    let mouse = MouseSettings { polling_rate: u32::MAX, ..MouseSettings::default() };
    let (moved, speed) = Kernel::new(&Profile::default(), &mouse).process(IVec2::new(1000, 0), 0.0);
    assert_eq!((moved, speed), (IVec2::new(1000, 0), 16_000.0));
}
