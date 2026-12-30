use mousecurve_core::accel::Profile;
use mousecurve_core::accel::{Axis, Mode, sample_curve};
use mousecurve_core::config::{Config, Source};
use std::f64::consts::TAU;

struct Imported {
    name: String,
    left_out: Vec<String>,
    curve: Profile,
}

fn import(text: &str) -> anyhow::Result<Imported> {
    let mut config = Config::default();
    let summary = config.import(Source::YeetMouse, text)?;
    Ok(Imported {
        name: config.profiles.name().to_owned(),
        left_out: summary.left_out,
        curve: config.profiles.current().clone(),
    })
}

/// YeetMouse's driver formulas (driver/accel_modes.c), as the reference.
fn reference(mode: &str, a: f64, e: f64, m: f64, k: f64, smooth: bool) -> impl Fn(f64) -> f64 {
    let mode = mode.to_owned();
    move |x: f64| {
        let (c, s) = ((m - 1.0).abs(), (m - 1.0).signum());
        match mode.as_str() {
            "AccelMode_Linear" if smooth => {
                let xc = c / 2.0 / a;
                if x < xc { 1.0 + s * a * x } else { 1.0 + s * (-c * xc / 2.0 / x + c) }
            }
            "AccelMode_Linear" => 1.0 + a * x,
            "AccelMode_Classic" if smooth => {
                let xc = (c / e).powf((e - 1.0).recip()) / a;
                let constant = -(e - 1.0) / e * c * xc;
                if x < xc { 1.0 + s * (a * x).powf(e - 1.0) } else { 1.0 + s * (constant / x + c) }
            }
            "AccelMode_Classic" => (a * x).powf(e - 1.0) + 1.0,
            "AccelMode_Power" => {
                let off = (m / (e + 1.0)).powf(e.recip()) / a;
                let pc = off * m * e / (e + 1.0);
                let plain = |x: f64| if x <= off { m } else { (a * x).powf(e) + pc / x };
                let xc = (k / (e + 1.0)).powf(e.recip()) / a;
                if smooth && x >= xc { ((a * xc).powf(e) * xc + pc - xc * k) / x + k } else { plain(x) }
            }
            "AccelMode_Motivity" => 1.0 + (a - 1.0) / (1.0 + (m - x).exp()),
            "AccelMode_Natural" => {
                if x <= m {
                    return 1.0;
                }
                let (n, aux) = (m - x, a / (e - 1.0).abs());
                let decay = (aux * n).exp();
                if smooth {
                    ((e - 1.0) * (decay / aux - n) - (e - 1.0) / aux) / x + 1.0
                } else {
                    (e - 1.0) * (1.0 - (m - decay * n) / x) + 1.0
                }
            }
            "AccelMode_Jump" => {
                let r = if e * m < 1.0 { 0.0 } else { TAU / (e * m) };
                let antiderivative = |x: f64| (a - 1.0) * (x + (1.0 + (r * (m - x)).exp()).ln() / r);
                match (smooth, r == 0.0) {
                    (false, false) => 1.0 + (a - 1.0) / (1.0 + (r * (m - x)).exp()),
                    (false, true) => {
                        if x <= m {
                            1.0
                        } else {
                            a
                        }
                    }
                    (true, false) => 1.0 + (antiderivative(x) - antiderivative(0.0)) / x,
                    (true, true) => {
                        if x <= m {
                            1.0
                        } else {
                            1.0 + (a - 1.0) * (x - m) / x
                        }
                    }
                }
            }
            other => panic!("no reference for {other}"),
        }
    }
}

fn settings(mode: &str, a: f64, e: f64, m: f64, k: f64, smooth: bool, extra: &str) -> String {
    format!(
        "sens=1\nratioYX=1\noutCap=0\ninCap=0\noffset=0\naccel={a}\nexponent={e}\nmidpoint={m}\nmotivity={k}\n\
         preScale=1\naccelMode={mode}\nuseSmoothing={}\nrotation=0\nas_threshold=0\nas_angle=0\nLUT_size=0\n\
         LUT_data=\nCC_data_aggregate=\n{extra}",
        u8::from(smooth)
    )
}

fn largest_difference(text: &str, expected: impl Fn(f64) -> f64) -> f64 {
    let profile = import(text).unwrap().curve;
    let speeds: Vec<f64> = (0..400).map(|i| f64::from(i) * 0.25 + 0.125).collect();
    let points = sample_curve(&profile, Axis::X, speeds);
    points
        .iter()
        .map(|point| (point.sensitivity / profile.sensitivity - expected(point.input_speed)).abs())
        .fold(0.0, f64::max)
}

#[test]
fn every_mode_matches_yeetmouse() {
    let cases = [
        ("AccelMode_Linear", 0.05, 1.8, 2.5, 1.5),
        ("AccelMode_Linear", 0.05, 1.8, 0.6, 1.5),
        ("AccelMode_Classic", 0.04, 2.5, 3.0, 1.5),
        ("AccelMode_Power", 0.2, 0.3, 0.8, 2.0),
        ("AccelMode_Natural", 0.1, 2.2, 3.0, 1.5),
        ("AccelMode_Jump", 1.8, 0.5, 20.0, 1.5),
        ("AccelMode_Jump", 1.8, 0.0, 20.0, 1.5),
        ("AccelMode_Motivity", 1.8, 1.8, 12.0, 1.5),
        ("AccelMode_Motivity", 1.8, 1.8, 3.0, 1.5),
    ];
    for (mode, a, e, m, k) in cases {
        for smooth in [false, true] {
            let text = settings(mode, a, e, m, k, smooth, "");
            let difference = largest_difference(&text, reference(mode, a, e, m, k, smooth));
            assert!(difference < 2e-3, "{mode} smooth={smooth} differs by {difference}");
        }
    }
}

#[test]
fn global_settings_fall_back_to_points() {
    let (a, e, m, k) = (0.04, 2.5, 3.0, 1.5);
    let text = settings("AccelMode_Classic", a, e, m, k, false, "offset=2\ninCap=60\noutCap=3\n");
    let classic = reference("AccelMode_Classic", a, e, m, k, false);
    let expected = |x: f64| {
        let inner = x.min(60.0) - 2.0;
        classic(if inner > 0.0 { inner } else { 0.01 }).min(3.0)
    };
    assert_eq!(import(&text).unwrap().curve.accel_x.mode, Mode::Lookup);
    let difference = largest_difference(&text, expected);
    assert!(difference < 1e-3, "differs by {difference}");
}

#[test]
fn reads_names_numbers_and_lookup_points() {
    let imported = import("sens=1.5\nratioYX=0.8\naccelMode=6\nLUT_size=2\nLUT_data=1,1;10,1.5;\n").unwrap();
    assert_eq!(imported.name, "YeetMouse");
    assert_eq!(imported.curve.accel_x.mode, Mode::Lookup);
    assert_eq!(imported.curve.accel_x.lookup_points, vec![[1.0, 1.0], [10.0, 1.5]]);
    assert_eq!((imported.curve.sensitivity, imported.curve.yx_ratio), (1.5, 0.8));
    let synchronous =
        import("accelMode=AccelMode_Synchronous\naccel=8\nexponent=1\nmidpoint=0.5\nmotivity=1.6").unwrap();
    assert_eq!(synchronous.curve.accel_x.mode, Mode::Synchronous);
    assert_eq!(synchronous.curve.accel_x.sync_speed, 8.0);
}

#[test]
fn angle_snapping_is_reported_as_left_out() {
    assert!(import("sens=1\nas_threshold=0").unwrap().left_out.is_empty());
    assert_eq!(import("sens=1\nas_threshold=10").unwrap().left_out, ["angle snapping"]);
}

#[test]
fn rejects_other_files() {
    assert!(import("hello world").is_err());
    assert!(import("accelMode=AccelMode_Unknown").is_err());
}
