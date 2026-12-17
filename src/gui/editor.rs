//! The controls for the active profile. Everything applies as you change it.

use super::info::{self, Info};
use adw::prelude::*;
use mousecurve::accel::{AccelArgs, CapMode, Mode, NORMALIZED_DPI, Profile};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Changed = Rc<dyn Fn()>;

/// A number in the curve's own settings, shown only for curves that use it.
struct CurveField {
    row: adw::SpinRow,
    read: fn(&AccelArgs) -> f64,
    write: fn(&mut AccelArgs, f64),
    shown: fn(&AccelArgs) -> bool,
}

/// A number that applies to the whole profile.
struct ProfileField {
    row: adw::SpinRow,
    read: fn(&Profile) -> f64,
    write: fn(&mut Profile, f64),
}

/// A number row. `info`, when not empty, goes behind an (i) button.
fn spin(title: &str, info: &str, range: (f64, f64), step: f64, digits: u32) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(range.0, range.1, step);
    row.set_title(title);
    row.set_digits(digits);
    row.set_numeric(true);
    if !info.is_empty() {
        info::add(&row, info);
    }
    row
}

fn has_cap(args: &AccelArgs) -> bool {
    matches!(args.mode, Mode::Classic | Mode::Power)
}

const MODES: [Mode; 8] = [
    Mode::NoAccel,
    Mode::Classic,
    Mode::Natural,
    Mode::Synchronous,
    Mode::Motivity,
    Mode::Power,
    Mode::Jump,
    Mode::Lookup,
];

fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::NoAccel => "Off",
        Mode::Classic => "Classic",
        Mode::Natural => "Natural",
        Mode::Synchronous => "Synchronous",
        Mode::Motivity => "Motivity (Legacy)",
        Mode::Power => "Power",
        Mode::Jump => "Jump",
        Mode::Lookup => "Lookup Table",
    }
}

fn mode_description(mode: Mode) -> &'static str {
    match mode {
        Mode::NoAccel => "The pointer moves at the same rate as your hand, however fast you move.",
        Mode::Classic => "Sensitivity rises steadily the faster you move.",
        Mode::Natural => "Sensitivity rises quickly, then levels off at a limit.",
        Mode::Synchronous => "Slower below the sync speed, faster above it.",
        Mode::Motivity => "The older form of Synchronous, with its original settings.",
        Mode::Power => "Sensitivity follows a power of your speed.",
        Mode::Jump => "Sensitivity switches to another value at a set speed.",
        Mode::Lookup => "Sensitivity follows points you enter.",
    }
}

const CAP_MODES: [CapMode; 3] = [CapMode::Output, CapMode::Input, CapMode::InputOutput];

fn cap_mode_label(mode: CapMode) -> &'static str {
    match mode {
        CapMode::Output => "Output",
        CapMode::Input => "Input",
        CapMode::InputOutput => "Both",
    }
}

fn curve_fields() -> Vec<CurveField> {
    vec![
        CurveField {
            row: spin("Acceleration", "How quickly sensitivity rises with speed.", (0.0, 10.0), 0.001, 4),
            read: |a| a.acceleration,
            write: |a, v| a.acceleration = v,
            shown: |a| a.mode == Mode::Classic,
        },
        CurveField {
            row: spin(
                "Power",
                "The shape of the rise. 2 is a straight line, higher bends upward.",
                (1.0, 10.0),
                0.05,
                2,
            ),
            read: |a| a.exponent_classic,
            write: |a, v| a.exponent_classic = v,
            shown: |a| a.mode == Mode::Classic,
        },
        CurveField {
            row: spin("Scale", "Higher reaches high sensitivity at lower speeds.", (0.0, 100.0), 0.01, 3),
            read: |a| a.scale,
            write: |a, v| a.scale = v,
            shown: |a| a.mode == Mode::Power,
        },
        CurveField {
            row: spin("Exponent", "How strongly speed raises sensitivity.", (0.0, 1.0), 0.005, 3),
            read: |a| a.exponent_power,
            write: |a, v| a.exponent_power = v,
            shown: |a| a.mode == Mode::Power,
        },
        CurveField {
            row: spin("Decay Rate", "How quickly sensitivity approaches the limit.", (0.0, 10.0), 0.005, 3),
            read: |a| a.decay_rate,
            write: |a, v| a.decay_rate = v,
            shown: |a| a.mode == Mode::Natural,
        },
        CurveField {
            row: spin("Gamma", "How sharply sensitivity changes around the sync speed.", (0.0, 10.0), 0.05, 2),
            read: |a| a.gamma,
            write: |a, v| a.gamma = v,
            shown: |a| a.mode == Mode::Synchronous,
        },
        CurveField {
            row: spin("Smoothness", "0 is a hard step, 1 is fully gradual.", (0.0, 1.0), 0.01, 2),
            read: |a| a.smooth,
            write: |a, v| a.smooth = v,
            shown: |a| matches!(a.mode, Mode::Jump | Mode::Synchronous),
        },
        CurveField {
            row: spin("Growth Rate", "How sharply sensitivity changes around the midpoint.", (-10.0, 10.0), 0.05, 2),
            read: |a| a.growth_rate,
            write: |a, v| a.growth_rate = v,
            shown: |a| a.mode == Mode::Motivity,
        },
        CurveField {
            row: spin("Motivity", "The ratio between the highest and the lowest sensitivity.", (1.0, 100.0), 0.05, 2),
            read: |a| a.motivity,
            write: |a, v| a.motivity = v,
            shown: |a| matches!(a.mode, Mode::Synchronous | Mode::Motivity),
        },
        CurveField {
            row: spin(
                "Sync Speed",
                "The speed where sensitivity is 1×, in counts per millisecond.",
                (0.0, 1000.0),
                0.1,
                2,
            ),
            read: |a| a.sync_speed,
            write: |a, v| a.sync_speed = v,
            shown: |a| a.mode == Mode::Synchronous,
        },
        CurveField {
            row: spin(
                "Midpoint",
                "The speed where sensitivity is 1×, in counts per millisecond.",
                (0.01, 1000.0),
                0.1,
                2,
            ),
            read: |a| a.midpoint,
            write: |a, v| a.midpoint = v,
            shown: |a| a.mode == Mode::Motivity,
        },
        CurveField {
            row: spin("Jump Speed", "In counts per millisecond.", (0.0, 1000.0), 0.1, 2),
            read: |a| a.cap.x,
            write: |a, v| a.cap.x = v,
            shown: |a| a.mode == Mode::Jump,
        },
        CurveField {
            row: spin("Jump Sensitivity", "The sensitivity above the jump speed.", (0.0, 100.0), 0.01, 3),
            read: |a| a.cap.y,
            write: |a, v| a.cap.y = v,
            shown: |a| a.mode == Mode::Jump,
        },
        CurveField {
            row: spin(
                "Speed Offset",
                "Below this speed nothing accelerates. In counts per millisecond.",
                (0.0, 1000.0),
                0.1,
                2,
            ),
            read: |a| a.input_offset,
            write: |a, v| a.input_offset = v,
            shown: |a| matches!(a.mode, Mode::Classic | Mode::Natural),
        },
        CurveField {
            row: spin("Limit", "The highest sensitivity.", (1.0, 100.0), 0.05, 2),
            read: |a| a.limit,
            write: |a, v| a.limit = v,
            shown: |a| a.mode == Mode::Natural,
        },
        CurveField {
            row: spin("Sensitivity Offset", "Added to the sensitivity at every speed.", (0.0, 100.0), 0.01, 3),
            read: |a| a.output_offset,
            write: |a, v| a.output_offset = v,
            shown: |a| a.mode == Mode::Power,
        },
        CurveField {
            row: spin(
                "Cap Speed",
                "The speed where the curve stops rising, in counts per millisecond.",
                (0.0, 1000.0),
                0.1,
                2,
            ),
            read: |a| a.cap.x,
            write: |a, v| a.cap.x = v,
            shown: |a| has_cap(a) && a.cap_mode != CapMode::Output,
        },
        CurveField {
            row: spin("Cap Sensitivity", "The highest sensitivity. 0 means no cap.", (0.0, 100.0), 0.01, 3),
            read: |a| a.cap.y,
            write: |a, v| a.cap.y = v,
            shown: |a| has_cap(a) && a.cap_mode != CapMode::Input,
        },
    ]
}

fn advanced_fields() -> Vec<ProfileField> {
    vec![
        ProfileField {
            row: spin("Vertical Ratio", "Vertical sensitivity relative to horizontal.", (0.01, 100.0), 0.01, 2),
            read: |p| p.yx_ratio,
            write: |p, v| p.yx_ratio = v,
        },
        ProfileField {
            row: spin("Rotation", "In degrees. Corrects a tilted grip.", (-180.0, 180.0), 0.5, 1),
            read: |p| p.rotation_degrees,
            write: |p, v| p.rotation_degrees = v,
        },
        ProfileField {
            row: spin(
                "Angle Snapping",
                "Movement within this many degrees of an axis snaps to it.",
                (0.0, 45.0),
                0.5,
                1,
            ),
            read: |p| p.snap_degrees,
            write: |p, v| p.snap_degrees = v,
        },
        ProfileField {
            row: spin(
                "Speed Smoothing",
                "Averages speed over time. The half-life in milliseconds, 0 is off.",
                (0.0, 1000.0),
                0.5,
                1,
            ),
            read: |p| p.speed.input_smooth_halflife,
            write: |p, v| p.speed.input_smooth_halflife = v,
        },
        ProfileField {
            row: spin(
                "Speed Limit",
                "Faster movement counts as this speed, in counts per millisecond. 0 is off.",
                (0.0, 1000.0),
                0.5,
                1,
            ),
            read: |p| p.speed_max,
            write: |p, v| p.speed_max = v,
        },
    ]
}

const ANISOTROPY_FIELDS: usize = 5;

/// Horizontal and vertical motion treated differently.
fn anisotropy_fields() -> Vec<ProfileField> {
    vec![
        ProfileField {
            row: spin("Speed Weight X", "How much horizontal motion counts toward speed.", (0.01, 100.0), 0.05, 2),
            read: |p| p.domain_weights.x,
            write: |p, v| p.domain_weights.x = v,
        },
        ProfileField {
            row: spin("Speed Weight Y", "How much vertical motion counts toward speed.", (0.01, 100.0), 0.05, 2),
            read: |p| p.domain_weights.y,
            write: |p, v| p.domain_weights.y = v,
        },
        ProfileField {
            row: spin("Acceleration Weight X", "How much acceleration horizontal motion gets.", (0.0, 100.0), 0.05, 2),
            read: |p| p.range_weights.x,
            write: |p, v| p.range_weights.x = v,
        },
        ProfileField {
            row: spin("Acceleration Weight Y", "How much acceleration vertical motion gets.", (0.0, 100.0), 0.05, 2),
            read: |p| p.range_weights.y,
            write: |p, v| p.range_weights.y = v,
        },
        ProfileField {
            row: spin(
                "Distance Norm",
                "How horizontal and vertical motion combine into speed. 2 is straight-line distance, higher favors the faster axis.",
                (0.1, 64.0),
                0.1,
                1,
            ),
            read: |p| p.speed.lp_norm,
            write: |p, v| p.speed.lp_norm = v,
        },
    ]
}

fn lookup_text(points: &[[f64; 2]]) -> String {
    points.iter().map(|[x, y]| format!("{x},{y}")).collect::<Vec<_>>().join("; ")
}

fn parse_lookup(text: &str) -> Option<Vec<[f64; 2]>> {
    text.split(';')
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (x, y) = pair.split_once(',')?;
            Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
        })
        .collect()
}

pub struct Editor {
    page: adw::PreferencesPage,
    top: adw::PreferencesGroup,
    profile: Rc<RefCell<Profile>>,
    changed: Changed,
    refreshing: Cell<bool>,
    header: RefCell<Option<gtk::Widget>>,
    sensitivity: adw::SpinRow,
    acceleration: adw::PreferencesGroup,
    mode: adw::ComboRow,
    mode_info: Info,
    cap_mode: adw::ComboRow,
    lookup: adw::EntryRow,
    curve_fields: Vec<CurveField>,
    gain: adw::SwitchRow,
    advanced_fields: Vec<ProfileField>,
    separate_axes: adw::ActionRow,
}

impl Editor {
    pub fn new(profile: Rc<RefCell<Profile>>, changed: Changed) -> Rc<Self> {
        let combo = |title: &str, labels: &[&str]| {
            adw::ComboRow::builder().title(title).model(&gtk::StringList::new(labels)).build()
        };
        let modes: Vec<&str> = MODES.iter().map(|m| mode_label(*m)).collect();
        let caps: Vec<&str> = CAP_MODES.iter().map(|m| cap_mode_label(*m)).collect();
        let editor = Rc::new(Self {
            page: adw::PreferencesPage::new(),
            top: adw::PreferencesGroup::builder().visible(false).build(),
            profile,
            changed,
            refreshing: Cell::new(false),
            header: RefCell::new(None),
            sensitivity: spin("Sensitivity", "Multiplies every movement.", (0.01, 20.0), 0.05, 2),
            acceleration: adw::PreferencesGroup::builder().title("Acceleration").build(),
            mode: combo("Curve", &modes),
            mode_info: Info::new(""),
            cap_mode: combo("Cap", &caps),
            lookup: adw::EntryRow::builder().title("Points").show_apply_button(true).build(),
            curve_fields: curve_fields(),
            gain: adw::SwitchRow::builder().title("Gain").build(),
            advanced_fields: advanced_fields().into_iter().chain(anisotropy_fields()).collect(),
            separate_axes: adw::ActionRow::builder()
                .title("Separate Vertical Curve")
                .subtitle("Set in the profile file")
                .build(),
        });
        editor.build();
        editor.refresh();
        editor
    }

    pub fn widget(&self) -> &adw::PreferencesPage {
        &self.page
    }

    /// Puts `widget` above the controls, scrolling with them, or takes it
    /// out again with `None`.
    pub fn set_header(&self, widget: Option<&gtk::Widget>) {
        if let Some(old) = self.header.take() {
            self.top.remove(&old);
        }
        if let Some(widget) = widget {
            self.top.add(widget);
            self.header.replace(Some(widget.clone()));
        }
        self.top.set_visible(widget.is_some());
    }

    fn build(self: &Rc<Self>) {
        self.page.add(&self.top);
        let basics = adw::PreferencesGroup::new();
        basics.add(&self.sensitivity);
        self.page.add(&basics);

        self.mode.add_suffix(&self.mode_info.button);
        info::add(&self.cap_mode, "Limit the curve by speed, by sensitivity, or both.");
        info::add(
            &self.gain,
            "Applies the curve to how output speed changes rather than to sensitivity directly. Gives smoother curves.",
        );
        info::add(&self.separate_axes, "The graph shows the vertical curve in orange.");
        self.lookup.add_suffix(
            &Info::new("Pairs of speed and sensitivity, separated by semicolons. For example: 1,1; 10,2").button,
        );
        self.acceleration.add(&self.mode);
        self.acceleration.add(&self.gain);
        // The curve's own values, then the cap.
        let is_cap = |field: &&CurveField| field.row.title().starts_with("Cap ");
        for field in self.curve_fields.iter().filter(|f| !is_cap(f)) {
            self.acceleration.add(&field.row);
        }
        self.acceleration.add(&self.cap_mode);
        for field in self.curve_fields.iter().filter(is_cap) {
            self.acceleration.add(&field.row);
        }
        self.acceleration.add(&self.lookup);
        self.page.add(&self.acceleration);

        let advanced = adw::ExpanderRow::builder().title("Advanced").build();
        let anisotropy = adw::ExpanderRow::builder().title("Anisotropy").build();
        anisotropy.add_suffix(&Info::new("Treat horizontal and vertical motion differently.").button);
        let first_anisotropy = self.advanced_fields.len() - ANISOTROPY_FIELDS;
        for (index, field) in self.advanced_fields.iter().enumerate() {
            if index < first_anisotropy {
                advanced.add_row(&field.row);
            } else {
                anisotropy.add_row(&field.row);
            }
        }
        advanced.add_row(&self.separate_axes);
        let group = adw::PreferencesGroup::new();
        group.add(&advanced);
        group.add(&anisotropy);
        self.page.add(&group);

        self.on_edit(&self.sensitivity, |editor, row| {
            editor.profile.borrow_mut().output_dpi = row.value() * NORMALIZED_DPI;
        });
        for (index, field) in self.curve_fields.iter().enumerate() {
            self.on_edit(&field.row, move |editor, row| {
                (editor.curve_fields[index].write)(&mut editor.profile.borrow_mut().accel_x, row.value());
            });
        }
        for (index, field) in self.advanced_fields.iter().enumerate() {
            self.on_edit(&field.row, move |editor, row| {
                (editor.advanced_fields[index].write)(&mut editor.profile.borrow_mut(), row.value());
            });
        }
        let weak = Rc::downgrade(self);
        self.mode.connect_selected_notify(move |row| {
            let Some(editor) = weak.upgrade() else { return };
            if editor.refreshing.get() {
                return;
            }
            if let Some(mode) = MODES.get(row.selected() as usize) {
                editor.profile.borrow_mut().accel_x.mode = *mode;
                editor.edited();
            }
        });
        let weak = Rc::downgrade(self);
        self.cap_mode.connect_selected_notify(move |row| {
            let Some(editor) = weak.upgrade() else { return };
            if editor.refreshing.get() {
                return;
            }
            if let Some(mode) = CAP_MODES.get(row.selected() as usize) {
                editor.profile.borrow_mut().accel_x.cap_mode = *mode;
                editor.edited();
            }
        });
        let weak = Rc::downgrade(self);
        self.gain.connect_active_notify(move |row| {
            let Some(editor) = weak.upgrade() else { return };
            if !editor.refreshing.get() {
                editor.profile.borrow_mut().accel_x.gain = row.is_active();
                editor.edited();
            }
        });
        let weak = Rc::downgrade(self);
        self.lookup.connect_apply(move |row| {
            let Some(editor) = weak.upgrade() else { return };
            match parse_lookup(&row.text()) {
                Some(points) => {
                    row.remove_css_class("error");
                    editor.profile.borrow_mut().accel_x.lookup_points = points;
                    editor.edited();
                }
                None => row.add_css_class("error"),
            }
        });
    }

    fn on_edit(self: &Rc<Self>, row: &adw::SpinRow, apply: impl Fn(&Self, &adw::SpinRow) + 'static) {
        let weak = Rc::downgrade(self);
        row.connect_value_notify(move |row| {
            let Some(editor) = weak.upgrade() else { return };
            if !editor.refreshing.get() {
                apply(&editor, row);
                editor.edited();
            }
        });
    }

    fn edited(&self) {
        self.update_visibility();
        (self.changed)();
    }

    /// Shows a problem with the profile under the Acceleration heading.
    pub fn show_problem(&self, problem: Option<&str>) {
        self.acceleration.set_description(problem);
        if problem.is_some() {
            self.acceleration.add_css_class("error");
        } else {
            self.acceleration.remove_css_class("error");
        }
    }

    fn update_visibility(&self) {
        let profile = self.profile.borrow();
        let args = &profile.accel_x;
        self.mode_info.set_text(mode_description(args.mode));
        for field in &self.curve_fields {
            field.row.set_visible((field.shown)(args));
        }
        self.gain.set_visible(args.mode != Mode::NoAccel);
        self.cap_mode.set_visible(has_cap(args));
        self.lookup.set_visible(args.mode == Mode::Lookup);
        self.separate_axes.set_visible(!profile.speed.whole);
    }

    /// Loads the profile's values into the controls.
    pub fn refresh(&self) {
        self.refreshing.set(true);
        {
            let profile = self.profile.borrow();
            let args = &profile.accel_x;
            self.sensitivity.set_value(profile.output_dpi / NORMALIZED_DPI);
            self.mode.set_selected(MODES.iter().position(|m| *m == args.mode).unwrap_or(0) as u32);
            self.cap_mode.set_selected(CAP_MODES.iter().position(|m| *m == args.cap_mode).unwrap_or(0) as u32);
            for field in &self.curve_fields {
                field.row.set_value((field.read)(args));
            }
            for field in &self.advanced_fields {
                field.row.set_value((field.read)(&profile));
            }
            self.gain.set_active(args.gain);
            self.lookup.set_text(&lookup_text(&args.lookup_points));
            self.lookup.remove_css_class("error");
        }
        self.update_visibility();
        self.refreshing.set(false);
    }
}
