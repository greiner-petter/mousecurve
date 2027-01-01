use super::controls::{NumberRow, Spec};
use adw::prelude::*;
use mousecurve_core::accel::{AccelArgs, CapMode, Mode, Profile};

pub struct Field<T> {
    pub row: NumberRow,
    spec: Spec,
    read: fn(&T) -> f64,
    pub write: fn(&mut T, f64),
}

impl<T: Default> Field<T> {
    fn new(spec: Spec, read: fn(&T) -> f64, write: fn(&mut T, f64)) -> Self {
        Self { row: NumberRow::new(spec, read(&T::default())), spec, read, write }
    }

    pub fn show(&self, value: &T) {
        self.row.show((self.read)(value));
    }

    pub fn changed(&self, value: &T) -> bool {
        !self.spec.same((self.read)(value), (self.read)(&T::default()))
    }
}

pub struct CurveField {
    pub field: Field<AccelArgs>,
    pub shown: fn(&AccelArgs) -> bool,
}

macro_rules! field {
    ($spec:expr, $($path:ident).+) => {
        Field::new($spec, |v| v.$($path).+, |v, x| v.$($path).+ = x)
    };
}

macro_rules! curve {
    ($spec:expr, $($path:ident).+, $shown:expr) => {
        CurveField { field: field!($spec, $($path).+), shown: $shown }
    };
}

pub fn has_cap(args: &AccelArgs) -> bool {
    matches!(args.mode, Mode::Classic | Mode::Power)
}

pub fn cap_speed_used(args: &AccelArgs) -> bool {
    has_cap(args) && args.cap_mode != CapMode::Output && args.cap.x > 0.0
}

pub fn cap_sensitivity_used(args: &AccelArgs) -> bool {
    has_cap(args) && args.cap_mode != CapMode::Input && args.cap.y > 0.0
}

fn speed(title: &'static str, info: &'static str, low: f64) -> Spec {
    Spec::new(title, info, (low, 1000.0), 0.5, 1).slider(low, 50.0)
}

pub fn sensitivity() -> Field<Profile> {
    field!(Spec::new("Sensitivity", "Multiplies every movement.", (0.01, 20.0), 0.05, 2).slider(0.1, 5.0), sensitivity)
}

pub fn curve_fields() -> Vec<CurveField> {
    let level = |title, info, low| Spec::new(title, info, (low, 100.0), 0.05, 2);
    vec![
        curve!(
            Spec::new("Acceleration", "How quickly sensitivity rises with speed.", (0.0001, 10.0), 0.001, 4)
                .slider(0.001, 0.2),
            acceleration,
            |a| a.mode == Mode::Classic
        ),
        curve!(
            Spec::new("Power", "The shape of the rise; 2 is a straight line.", (1.01, 10.0), 0.1, 2).slider(1.1, 5.0),
            exponent_classic,
            |a| a.mode == Mode::Classic
        ),
        curve!(
            Spec::new("Scale", "Higher reaches high sensitivity at lower speeds.", (0.001, 100.0), 0.01, 3)
                .slider(0.1, 10.0),
            scale,
            |a| a.mode == Mode::Power
        ),
        curve!(
            Spec::new("Exponent", "How strongly speed raises sensitivity.", (0.001, 1.0), 0.01, 3).slider(0.01, 1.0),
            exponent_power,
            |a| a.mode == Mode::Power
        ),
        curve!(
            Spec::new("Decay Rate", "How quickly sensitivity approaches the limit.", (0.001, 10.0), 0.01, 3)
                .slider(0.01, 1.0),
            decay_rate,
            |a| a.mode == Mode::Natural
        ),
        curve!(speed("Sync Speed", "Where sensitivity is 1×, in counts per millisecond.", 0.1), sync_speed, |a| a
            .mode
            == Mode::Synchronous),
        curve!(speed("Midpoint", "Where sensitivity is 1×, in counts per millisecond.", 0.1), midpoint, |a| a.mode
            == Mode::Motivity),
        curve!(speed("Jump Speed", "Where sensitivity switches, in counts per millisecond.", 0.1), cap.x, |a| a.mode
            == Mode::Jump),
        curve!(level("Jump Sensitivity", "The sensitivity above the jump speed.", 0.0).slider(0.1, 5.0), cap.y, |a| a
            .mode
            == Mode::Jump),
        curve!(
            level("Motivity", "The highest sensitivity; the lowest is 1 divided by it.", 1.01).slider(1.05, 5.0),
            motivity,
            |a| matches!(a.mode, Mode::Synchronous | Mode::Motivity)
        ),
        curve!(
            Spec::new("Gamma", "How sharply sensitivity changes around the sync speed.", (0.01, 10.0), 0.1, 2)
                .slider(0.1, 5.0),
            gamma,
            |a| a.mode == Mode::Synchronous
        ),
        curve!(
            Spec::new("Growth Rate", "How sharply sensitivity changes around the midpoint.", (-10.0, 10.0), 0.1, 2)
                .slider(-2.0, 4.0),
            growth_rate,
            |a| a.mode == Mode::Motivity
        ),
        curve!(
            Spec::new("Smoothness", "0 is a hard step, 1 is fully gradual.", (0.0, 1.0), 0.05, 2).slider(0.0, 1.0),
            smooth,
            |a| matches!(a.mode, Mode::Jump | Mode::Synchronous)
        ),
        curve!(
            speed("Speed Offset", "Below this speed nothing accelerates, in counts per millisecond.", 0.0),
            input_offset,
            |a| matches!(a.mode, Mode::Classic | Mode::Natural)
        ),
        curve!(level("Limit", "The sensitivity that fast movement approaches.", 0.0).slider(1.0, 5.0), limit, |a| a
            .mode
            == Mode::Natural),
        curve!(level("Sensitivity Offset", "The lowest sensitivity.", 0.0).slider(0.0, 5.0), output_offset, |a| a.mode
            == Mode::Power),
    ]
}

pub fn cap_fields() -> Vec<CurveField> {
    vec![
        curve!(
            speed("Cap Speed", "Where the curve stops rising, in counts per millisecond.", 0.1),
            cap.x,
            cap_speed_used
        ),
        curve!(
            Spec::new("Cap Sensitivity", "The highest sensitivity.", (0.01, 100.0), 0.05, 2).slider(1.0, 5.0),
            cap.y,
            cap_sensitivity_used
        ),
    ]
}

pub struct Section {
    pub group: adw::PreferencesGroup,
    /// Whether it does nothing while the directions have curves of their own.
    pub linked_only: bool,
    pub fields: Vec<Field<Profile>>,
}

pub fn sections() -> Vec<Section> {
    let ratio = |title, info| Spec::new(title, info, (0.01, 100.0), 0.05, 2).slider(0.1, 5.0);
    let half_life = |title, info| Spec::new(title, info, (0.0, 1000.0), 1.0, 1).slider(0.0, 100.0);
    let weight = |title, info, low| Spec::new(title, info, (low, 100.0), 0.05, 2).slider(low, 5.0);
    let section = |title, linked_only, fields: Vec<Field<Profile>>| {
        let group = adw::PreferencesGroup::builder().title(title).build();
        for field in &fields {
            group.add(&field.row.row);
        }
        Section { group, linked_only, fields }
    };
    vec![
        section(
            "Direction",
            false,
            vec![
                field!(ratio("Vertical", "Vertical sensitivity relative to horizontal."), yx_ratio),
                field!(ratio("Left vs. Right", "Sensitivity moving left, relative to right."), lr_ratio),
                field!(ratio("Up vs. Down", "Sensitivity moving up, relative to down."), ud_ratio),
                field!(
                    Spec::new("Rotation", "Turns all movement, in degrees.", (-180.0, 180.0), 0.5, 1)
                        .slider(-45.0, 45.0),
                    rotation_degrees
                ),
                field!(
                    Spec::new(
                        "Angle Snapping",
                        "Movement this many degrees from an axis snaps to it.",
                        (0.0, 45.0),
                        0.5,
                        1
                    )
                    .slider(0.0, 45.0),
                    snap_degrees
                ),
            ],
        ),
        section(
            "Smoothing",
            false,
            vec![
                field!(
                    half_life("Speed", "Half-life of the measured speed in milliseconds; 0 is off."),
                    speed.input_smooth_halflife
                ),
                field!(
                    half_life("Sensitivity", "Half-life of the sensitivity in milliseconds; 0 is off."),
                    speed.scale_smooth_halflife
                ),
                field!(
                    half_life("Pointer", "Half-life of the pointer's movement in milliseconds; 0 is off."),
                    speed.output_smooth_halflife
                ),
            ],
        ),
        section(
            "Speed Limits",
            false,
            vec![
                field!(speed("Minimum", "Slower movement counts as this speed; 0 is off.", 0.0), speed_min),
                field!(speed("Maximum", "Faster movement counts as this speed; 0 is off.", 0.0), speed_max),
            ],
        ),
        section(
            "Anisotropy",
            true,
            vec![
                field!(
                    weight("Horizontal Speed", "How much horizontal motion counts toward speed.", 0.01),
                    domain_weights.x
                ),
                field!(
                    weight("Vertical Speed", "How much vertical motion counts toward speed.", 0.01),
                    domain_weights.y
                ),
                field!(
                    Spec::new(
                        "Distance Norm",
                        "How the axes combine into speed; 2 is straight-line.",
                        (0.1, 64.0),
                        0.5,
                        1
                    )
                    .slider(0.5, 16.0),
                    speed.lp_norm
                ),
                field!(
                    weight("Horizontal Acceleration", "How much acceleration horizontal motion gets.", 0.0),
                    range_weights.x
                ),
                field!(
                    weight("Vertical Acceleration", "How much acceleration vertical motion gets.", 0.0),
                    range_weights.y
                ),
            ],
        ),
    ]
}
