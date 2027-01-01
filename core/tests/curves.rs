use mousecurve_core::accel::{AccelArgs, Axis, CapMode, Mode, Profile, Vec2, sample_curve};

fn sensitivity(args: &AccelArgs, speed: f64) -> f64 {
    let profile = Profile { accel_x: args.clone(), ..Profile::default() };
    sample_curve(&profile, Axis::X, [speed])[0].sensitivity
}

fn args(mode: Mode, gain: bool) -> AccelArgs {
    AccelArgs { mode, gain, ..AccelArgs::default() }
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "expected {expected}, got {actual}");
}

fn gain_at(args: AccelArgs, speed: f64) -> f64 {
    let profile = Profile { accel_x: args, ..Profile::default() };
    sample_curve(&profile, Axis::X, [speed])[0].gain
}

#[test]
fn no_accel_is_flat() {
    let curve = AccelArgs::default();
    for speed in [0.0, 1.0, 50.0, 1e4] {
        assert_eq!(sensitivity(&curve, speed), 1.0);
    }
}

#[test]
fn classic_with_exponent_two_grows_linearly() {
    let curve = AccelArgs { acceleration: 0.05, cap: Vec2::new(0.0, 0.0), ..args(Mode::Classic, false) };
    assert_close(sensitivity(&curve, 10.0), 1.5, 1e-12);
    assert_close(sensitivity(&curve, 30.0), 2.5, 1e-12);
}

#[test]
fn classic_respects_input_offset() {
    let curve =
        AccelArgs { input_offset: 4.0, acceleration: 0.1, cap: Vec2::new(0.0, 0.0), ..args(Mode::Classic, false) };
    assert_eq!(sensitivity(&curve, 3.0), 1.0);
    assert_close(sensitivity(&curve, 14.0), 1.0 + 0.1 * 100.0 / 14.0, 1e-12);
}

#[test]
fn classic_legacy_output_cap_limits_sensitivity() {
    let curve = AccelArgs { acceleration: 0.05, cap: Vec2::new(0.0, 2.0), ..args(Mode::Classic, false) };
    assert_close(sensitivity(&curve, 500.0), 2.0, 1e-12);
}

#[test]
fn classic_gain_output_cap_limits_gain() {
    let curve = AccelArgs { acceleration: 0.05, cap: Vec2::new(0.0, 2.0), ..args(Mode::Classic, true) };
    assert_close(gain_at(curve, 800.0), 2.0, 1e-6);
}

#[test]
fn classic_gain_input_output_cap_passes_through_point() {
    let curve = AccelArgs {
        cap: Vec2::new(20.0, 2.5),
        cap_mode: CapMode::InputOutput,
        exponent_classic: 2.0,
        ..args(Mode::Classic, true)
    };
    assert_close(gain_at(curve.clone(), 20.0), 2.5, 1e-2);
    assert_close(gain_at(curve, 300.0), 2.5, 1e-6);
}

#[test]
fn power_gain_output_cap_limits_gain() {
    let curve = AccelArgs { scale: 0.5, exponent_power: 0.3, cap: Vec2::new(0.0, 2.0), ..args(Mode::Power, true) };
    assert_close(gain_at(curve, 1e4), 2.0, 1e-6);
}

#[test]
fn power_legacy_is_scaled_power() {
    let curve = AccelArgs { scale: 0.5, exponent_power: 0.3, cap: Vec2::new(0.0, 0.0), ..args(Mode::Power, false) };
    assert_close(sensitivity(&curve, 20.0), 10f64.powf(0.3), 1e-12);
}

#[test]
fn power_output_offset_is_minimum_sensitivity() {
    let curve = AccelArgs {
        scale: 0.5,
        exponent_power: 0.3,
        output_offset: 0.8,
        cap: Vec2::new(0.0, 0.0),
        ..args(Mode::Power, false)
    };
    assert_close(sensitivity(&curve, 0.01), 0.8, 1e-12);
}

#[test]
fn natural_approaches_its_limit() {
    let legacy = AccelArgs { limit: 2.2, decay_rate: 0.12, ..args(Mode::Natural, false) };
    assert_close(sensitivity(&legacy, 1e5), 2.2, 1e-3);
    let gain = AccelArgs { limit: 2.2, decay_rate: 0.12, ..args(Mode::Natural, true) };
    assert_close(gain_at(gain, 500.0), 2.2, 1e-6);
}

#[test]
fn sharp_jump_switches_at_the_step() {
    let legacy = AccelArgs { cap: Vec2::new(10.0, 1.8), smooth: 0.0, ..args(Mode::Jump, false) };
    assert_eq!(sensitivity(&legacy, 9.9), 1.0);
    assert_close(sensitivity(&legacy, 10.1), 1.8, 1e-12);
    let gain = AccelArgs { cap: Vec2::new(10.0, 1.8), smooth: 0.0, ..args(Mode::Jump, true) };
    assert_eq!(sensitivity(&gain, 9.9), 1.0);
    assert_close(sensitivity(&gain, 20.0), 1.0 + 0.8 * 10.0 / 20.0, 1e-12);
}

#[test]
fn smooth_jump_is_halfway_at_the_step() {
    let legacy = AccelArgs { cap: Vec2::new(10.0, 1.8), smooth: 0.5, ..args(Mode::Jump, false) };
    assert_close(sensitivity(&legacy, 10.0), 1.4, 1e-12);
}

#[test]
fn jump_smoothing_fades_in_without_a_threshold() {
    for gain in [false, true] {
        let at = |smooth| sensitivity(&AccelArgs { cap: Vec2::new(1.0, 2.0), smooth, ..args(Mode::Jump, gain) }, 1.1);
        assert_close(at(0.999), at(1.001), 1e-3);
        assert_close(at(1e-6), at(0.0), 1e-6);
    }
}

#[test]
fn smooth_jump_gain_is_the_slope_of_its_output() {
    for smooth in [0.02, 0.5, 3.0] {
        let jump = |gain| AccelArgs { cap: Vec2::new(10.0, -1.0), smooth, ..args(Mode::Jump, gain) };
        for speed in [0.5, 9.0, 10.0, 11.0, 300.0] {
            assert_close(gain_at(jump(true), speed), sensitivity(&jump(false), speed), 1e-3);
        }
    }
}

#[test]
fn synchronous_is_one_at_sync_speed_and_bounded_by_motivity() {
    for smooth in [0.0, 0.4] {
        let curve = AccelArgs { sync_speed: 8.0, motivity: 1.6, gamma: 1.2, smooth, ..args(Mode::Synchronous, false) };
        assert_close(sensitivity(&curve, 8.0), 1.0, 1e-12);
        assert_close(sensitivity(&curve, 1e6), 1.6, 1e-9);
        assert_close(sensitivity(&curve, 1e-6), 1.0 / 1.6, 1e-9);
    }
}

#[test]
fn synchronous_gain_tracks_motivity_far_from_sync_speed() {
    let curve = AccelArgs { sync_speed: 8.0, motivity: 1.6, gamma: 1.0, smooth: 0.5, ..args(Mode::Synchronous, true) };
    assert_close(gain_at(curve.clone(), 400.0), 1.6, 1e-2);
    let sensitivity = sensitivity(&curve, 0.05);
    assert_close(sensitivity, 1.0 / 1.6, 1e-2);
}

#[test]
fn lookup_sensitivity_interpolates_between_points() {
    let curve = AccelArgs { lookup_points: vec![[1.0, 1.0], [5.0, 1.4], [20.0, 2.0]], ..args(Mode::Lookup, false) };
    assert_close(sensitivity(&curve, 5.0), 1.4, 1e-6);
    assert_close(sensitivity(&curve, 3.0), 1.2, 1e-6);
    assert_close(sensitivity(&curve, 0.5), 1.0, 1e-6);
}

#[test]
fn lookup_velocity_divides_by_speed() {
    let curve = AccelArgs { lookup_points: vec![[1.0, 1.0], [10.0, 20.0]], ..args(Mode::Lookup, true) };
    assert_close(sensitivity(&curve, 10.0), 2.0, 1e-6);
}

#[test]
fn range_weight_scales_the_effect() {
    let curve = AccelArgs { acceleration: 0.05, cap: Vec2::new(0.0, 0.0), ..args(Mode::Classic, false) };
    let profile = Profile { accel_x: curve, range_weights: Vec2::new(0.5, 1.0), ..Profile::default() };
    assert_close(sample_curve(&profile, Axis::X, [10.0])[0].sensitivity, 1.25, 1e-12);
}

/// Raw Accel 1.5's Motivity sigmoid, written the way that version wrote it.
fn motivity_1_5(x: f64, growth_rate: f64, motivity: f64, midpoint: f64) -> f64 {
    let accel = growth_rate.exp();
    let motivity = 2.0 * motivity.ln();
    let denominator = (accel * (midpoint.ln() - x.ln())).exp() + 1.0;
    (motivity / denominator - motivity / 2.0).exp()
}

#[test]
fn motivity_matches_raw_accel_1_5() {
    for (growth_rate, motivity, midpoint) in [(1.0, 1.5, 5.0), (0.3, 2.2, 12.0), (-0.5, 1.2, 3.0)] {
        let curve = AccelArgs { growth_rate, motivity, midpoint, ..args(Mode::Motivity, false) };
        for x in [0.5, 2.0, 5.0, 9.0, 40.0] {
            let expected = motivity_1_5(x, growth_rate, motivity, midpoint);
            assert!(
                (sensitivity(&curve, x) - expected).abs() < 1e-9,
                "x={x}: {} vs {expected}",
                sensitivity(&curve, x)
            );
        }
    }
}

#[test]
fn synchronous_gain_has_no_visible_steps() {
    let profile = Profile {
        accel_x: AccelArgs { sync_speed: 8.0, motivity: 1.6, gamma: 1.0, smooth: 0.5, ..args(Mode::Synchronous, true) },
        ..Profile::default()
    };
    let speeds = (20..=800).map(|i| f64::from(i) * 0.05);
    let gains: Vec<f64> = sample_curve(&profile, Axis::X, speeds).iter().map(|p| p.gain).collect();
    let largest_kink = gains.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f64::max);
    assert!(largest_kink < 1e-3, "gain kinks by {largest_kink}");
}

#[test]
fn speed_limits_change_how_fast_movement_counts() {
    let profile = Profile { speed_min: 2.0, speed_max: 10.0, sensitivity: 1.5, ..Profile::default() };
    let points = sample_curve(&profile, Axis::X, [1.0, 5.0, 20.0]);
    let outputs: Vec<f64> = points.iter().map(|point| point.output_speed).collect();
    let sensitivities: Vec<f64> = points.iter().map(|point| point.sensitivity).collect();
    assert_eq!(outputs, [3.0, 7.5, 15.0]);
    assert_eq!(sensitivities, [3.0, 1.5, 0.75]);
}
