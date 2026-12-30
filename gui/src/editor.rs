use super::controls::{Spec, combo_row, info, spin_row, switch_row};
use adw::prelude::*;
use mousecurve_core::accel::{AccelArgs, CapMode, Mode, Profile};
use mousecurve_core::config::Config;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Changed = Rc<dyn Fn()>;
type ActiveChanged = Rc<dyn Fn(bool)>;

const MODES: [(Mode, &str, &str); 8] = [
    (Mode::NoAccel, "Off", "The pointer moves at the same rate as your hand, however fast you move."),
    (Mode::Classic, "Classic", "Sensitivity rises steadily the faster you move."),
    (Mode::Natural, "Natural", "Sensitivity rises quickly, then levels off at a limit."),
    (Mode::Synchronous, "Synchronous", "Slower below the sync speed, faster above it."),
    (Mode::Power, "Power", "Sensitivity follows a power of your speed."),
    (Mode::Jump, "Jump", "Sensitivity switches to another value at a set speed."),
    (Mode::Lookup, "Lookup", "Sensitivity follows points you enter."),
    (Mode::Motivity, "Motivity", "The older form of Synchronous, with its original settings."),
];

const CAP_MODES: [(CapMode, &str); 3] =
    [(CapMode::Output, "Sensitivity"), (CapMode::Input, "Speed"), (CapMode::InputOutput, "Both")];

const AXES: [&str; 3] = ["horizontal", "linked", "vertical"];

fn mode_shape(mode: Mode, t: f64) -> f64 {
    match mode {
        Mode::NoAccel => 0.45,
        Mode::Classic => 0.2 + 0.65 * t.powf(1.25),
        Mode::Natural => 0.2 + 0.65 * (1.0 - (-4.0 * t).exp()),
        Mode::Synchronous => 0.2 + 0.6 / (1.0 + (-12.0 * (t - 0.5)).exp()),
        Mode::Motivity => 0.2 + 0.6 / (1.0 + (-7.0 * (t - 0.5)).exp()),
        Mode::Power => 0.2 + 0.65 * t.powf(0.45),
        Mode::Jump => 0.25 + 0.5 / (1.0 + (-60.0 * (t - 0.5)).exp()),
        Mode::Lookup => 0.0,
    }
}

const LOOKUP_SHAPE: [(f64, f64); 5] = [(0.0, 0.25), (0.3, 0.4), (0.55, 0.45), (0.8, 0.75), (1.0, 0.8)];

fn mode_thumbnail(mode: Mode) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().content_width(44).content_height(26).halign(gtk::Align::Center).build();
    area.set_draw_func(move |area, cr, width, height| {
        cr.set_source_color(&area.color());
        let (width, height) = (f64::from(width), f64::from(height));
        let pad = 3.0;
        let point = |(t, y): (f64, f64)| (pad + t * (width - 2.0 * pad), height - pad - y * (height - 2.0 * pad));
        let points: Vec<(f64, f64)> = if mode == Mode::Lookup {
            LOOKUP_SHAPE.to_vec()
        } else {
            (0..=40).map(|step| f64::from(step) / 40.0).map(|t| (t, mode_shape(mode, t))).collect()
        };
        cr.set_line_width(2.0);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        for &shape_point in &points {
            let (x, y) = point(shape_point);
            cr.line_to(x, y);
        }
        let _ = cr.stroke();
        if mode == Mode::Lookup {
            for &shape_point in &points {
                let (x, y) = point(shape_point);
                cr.arc(x, y, 2.2, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
        }
    });
    area
}

/// Two chain links, apart when the curves are separate.
fn link_icon(linked: Rc<Cell<bool>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().content_width(16).content_height(16).build();
    area.set_draw_func(move |area, cr, width, height| {
        cr.set_source_color(&area.color());
        cr.translate(f64::from(width) / 2.0, f64::from(height) / 2.0);
        cr.rotate(-std::f64::consts::FRAC_PI_4);
        cr.set_line_width(1.7);
        let (length, thickness) = (8.0, 5.0);
        let offset = if linked.get() { 3.0 } else { 5.0 };
        for center in [-offset, offset] {
            let (left, right) = (center - length / 2.0 + thickness / 2.0, center + length / 2.0 - thickness / 2.0);
            let radius = thickness / 2.0;
            cr.new_sub_path();
            cr.arc(right, 0.0, radius, -std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
            cr.arc(left, 0.0, radius, std::f64::consts::FRAC_PI_2, 3.0 * std::f64::consts::FRAC_PI_2);
            cr.close_path();
            let _ = cr.stroke();
        }
    });
    area
}

fn has_cap(args: &AccelArgs) -> bool {
    matches!(args.mode, Mode::Classic | Mode::Power)
}

struct Field<T> {
    spec: Spec,
    row: adw::SpinRow,
    read: fn(&T) -> f64,
    write: fn(&mut T, f64),
}

impl<T: Default> Field<T> {
    fn new(spec: Spec, read: fn(&T) -> f64, write: fn(&mut T, f64)) -> Self {
        Self { row: spin_row(&spec, read(&T::default())), spec, read, write }
    }

    fn changed(&self, value: &T) -> bool {
        !self.spec.same((self.read)(value), (self.read)(&T::default()))
    }
}

struct CurveField {
    field: Field<AccelArgs>,
    shown: fn(&AccelArgs) -> bool,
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

fn curve_fields() -> Vec<CurveField> {
    let speed = |title, subtitle| Spec::new(title, subtitle, (0.0, 1000.0), 0.5, 1);
    vec![
        curve!(
            Spec::new("Acceleration", "How quickly sensitivity rises with speed.", (0.0, 10.0), 0.001, 4),
            acceleration,
            |a| a.mode == Mode::Classic
        ),
        curve!(
            Spec::new("Power", "The shape of the rise; 2 is a straight line.", (1.0, 10.0), 0.1, 2),
            exponent_classic,
            |a| a.mode == Mode::Classic
        ),
        curve!(
            Spec::new("Scale", "Higher reaches high sensitivity at lower speeds.", (0.0, 100.0), 0.01, 3),
            scale,
            |a| a.mode == Mode::Power
        ),
        curve!(
            Spec::new("Exponent", "How strongly speed raises sensitivity.", (0.0, 1.0), 0.01, 3),
            exponent_power,
            |a| a.mode == Mode::Power
        ),
        curve!(
            Spec::new("Decay Rate", "How quickly sensitivity approaches the limit.", (0.0, 10.0), 0.01, 3),
            decay_rate,
            |a| a.mode == Mode::Natural
        ),
        curve!(
            Spec::new("Gamma", "How sharply sensitivity changes around the sync speed.", (0.0, 10.0), 0.1, 2),
            gamma,
            |a| a.mode == Mode::Synchronous
        ),
        curve!(
            Spec::new("Smoothness", "0 is a hard step, 1 is fully gradual.", (0.0, 1.0), 0.05, 2),
            smooth,
            |a| matches!(a.mode, Mode::Jump | Mode::Synchronous)
        ),
        curve!(
            Spec::new("Growth Rate", "How sharply sensitivity changes around the midpoint.", (-10.0, 10.0), 0.1, 2),
            growth_rate,
            |a| a.mode == Mode::Motivity
        ),
        curve!(
            Spec::new("Motivity", "The ratio between the highest and lowest sensitivity.", (1.0, 100.0), 0.1, 2),
            motivity,
            |a| matches!(a.mode, Mode::Synchronous | Mode::Motivity)
        ),
        curve!(speed("Sync Speed", "Where sensitivity is 1×, in counts per millisecond."), sync_speed, |a| a.mode
            == Mode::Synchronous),
        curve!(speed("Midpoint", "Where sensitivity is 1×, in counts per millisecond."), midpoint, |a| a.mode
            == Mode::Motivity),
        curve!(speed("Jump Speed", "Where sensitivity switches, in counts per millisecond."), cap.x, |a| a.mode
            == Mode::Jump),
        curve!(
            Spec::new("Jump Sensitivity", "The sensitivity above the jump speed.", (0.0, 100.0), 0.1, 2),
            cap.y,
            |a| a.mode == Mode::Jump
        ),
        curve!(
            speed("Speed Offset", "Below this speed nothing accelerates, in counts per millisecond."),
            input_offset,
            |a| matches!(a.mode, Mode::Classic | Mode::Natural)
        ),
        curve!(Spec::new("Limit", "The highest sensitivity.", (1.0, 100.0), 0.1, 2), limit, |a| a.mode
            == Mode::Natural),
        curve!(
            Spec::new("Sensitivity Offset", "Added to the sensitivity at every speed.", (0.0, 100.0), 0.1, 2),
            output_offset,
            |a| a.mode == Mode::Power
        ),
        curve!(speed("Cap Speed", "Where the curve stops rising, in counts per millisecond."), cap.x, |a| has_cap(a)
            && a.cap_mode != CapMode::Output),
        curve!(
            Spec::new("Cap Sensitivity", "The highest sensitivity; 0 means no cap.", (0.0, 100.0), 0.1, 2),
            cap.y,
            |a| has_cap(a) && a.cap_mode != CapMode::Input
        ),
    ]
}

struct Section {
    row: adw::ExpanderRow,
    unchanged: &'static str,
    shared_only: bool,
    fields: Vec<Field<Profile>>,
}

fn sections() -> Vec<Section> {
    let ratio = |title, subtitle| Spec::new(title, subtitle, (0.01, 100.0), 0.05, 2);
    let degrees = |title, subtitle, range| Spec::new(title, subtitle, range, 0.5, 1);
    let half_life = |title| Spec::new(title, "Half-life in milliseconds; 0 is off.", (0.0, 1000.0), 1.0, 1);
    let speed = |title, subtitle| Spec::new(title, subtitle, (0.0, 1000.0), 0.5, 1);
    let weight = |title, subtitle, low| Spec::new(title, subtitle, (low, 100.0), 0.05, 2);
    let section = |title, unchanged, shared_only, fields: Vec<Field<Profile>>| {
        let row = adw::ExpanderRow::builder().title(title).build();
        for field in &fields {
            row.add_row(&field.row);
        }
        Section { row, unchanged, shared_only, fields }
    };
    vec![
        section(
            "Direction",
            "Default",
            false,
            vec![
                field!(ratio("Vertical", "Vertical sensitivity relative to horizontal."), yx_ratio),
                field!(ratio("Left vs. Right", "Sensitivity moving left, relative to right."), lr_ratio),
                field!(ratio("Up vs. Down", "Sensitivity moving up, relative to down."), ud_ratio),
                field!(degrees("Rotation", "Turns all movement, in degrees.", (-180.0, 180.0)), rotation_degrees),
                field!(
                    degrees("Angle Snapping", "Movement this many degrees from an axis snaps to it.", (0.0, 45.0)),
                    snap_degrees
                ),
            ],
        ),
        section(
            "Smoothing",
            "Off",
            false,
            vec![
                field!(half_life("Speed"), speed.input_smooth_halflife),
                field!(half_life("Sensitivity"), speed.scale_smooth_halflife),
                field!(half_life("Pointer"), speed.output_smooth_halflife),
            ],
        ),
        section(
            "Speed Limits",
            "None",
            false,
            vec![
                field!(speed("Minimum", "Slower movement counts as this speed; 0 is off."), speed_min),
                field!(speed("Maximum", "Faster movement counts as this speed; 0 is off."), speed_max),
            ],
        ),
        section(
            "Anisotropy",
            "Default",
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
                    ),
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
    header: adw::PreferencesGroup,
    header_widget: RefCell<Option<gtk::Widget>>,
    config: Rc<RefCell<Config>>,
    changed: Changed,
    active_changed: ActiveChanged,
    refreshing: Cell<bool>,
    vertical: Cell<bool>,
    active: adw::SwitchRow,
    adjustable: Vec<adw::PreferencesGroup>,
    sensitivity: Field<Profile>,
    axes: adw::ToggleGroup,
    linked: Rc<Cell<bool>>,
    link: gtk::DrawingArea,
    tiles: Vec<(Mode, gtk::ToggleButton, gtk::Overlay)>,
    parameters: adw::PreferencesGroup,
    curve_fields: Vec<CurveField>,
    cap_mode: adw::ComboRow,
    lookup: adw::EntryRow,
    gain: adw::SwitchRow,
    sections: Vec<Section>,
}

impl Editor {
    pub fn new(config: Rc<RefCell<Config>>, changed: Changed, active_changed: ActiveChanged) -> Rc<Self> {
        let linked = Rc::new(Cell::new(true));
        let link = link_icon(Rc::clone(&linked));
        let axes = adw::ToggleGroup::builder().homogeneous(true).build();
        axes.add(adw::Toggle::builder().name(AXES[0]).label("Horizontal").build());
        axes.add(adw::Toggle::builder().name(AXES[1]).child(&link).tooltip("One curve for both directions").build());
        axes.add(adw::Toggle::builder().name(AXES[2]).label("Vertical").build());
        let tiles = MODES
            .iter()
            .map(|&(mode, label, description)| {
                let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).build();
                content.append(&mode_thumbnail(mode));
                content.append(&gtk::Label::new(Some(label)));
                let tile = gtk::ToggleButton::builder().child(&content).hexpand(true).build();
                let corner = info(description);
                corner.set_halign(gtk::Align::End);
                corner.set_valign(gtk::Align::Start);
                let overlay = gtk::Overlay::builder().child(&tile).build();
                overlay.add_overlay(&corner);
                (mode, tile, overlay)
            })
            .collect();
        let active = adw::SwitchRow::builder().title("Acceleration").build();
        active.add_suffix(&info("When off, mice move as if mousecurve were not there."));
        let defaults = AccelArgs::default();
        let cap_default = CAP_MODES.iter().position(|(mode, _)| *mode == defaults.cap_mode).unwrap_or(0) as u32;
        let cap_mode = combo_row(
            "Cap",
            "Limit the curve by sensitivity, by speed, or both.",
            &CAP_MODES.map(|(_, label)| label),
            cap_default,
        );
        let lookup = adw::EntryRow::builder().title("Points").show_apply_button(true).build();
        lookup.add_suffix(&info("Pairs of speed and sensitivity, separated by semicolons. For example: 1,1; 10,2"));
        let gain = switch_row(
            "Gain",
            "Applies the curve to how output speed changes rather than to sensitivity directly. Gives smoother curves.",
            defaults.gain,
        );
        let editor = Self {
            page: adw::PreferencesPage::new(),
            header: adw::PreferencesGroup::builder().visible(false).build(),
            header_widget: RefCell::new(None),
            config,
            changed,
            active_changed,
            refreshing: Cell::new(false),
            vertical: Cell::new(false),
            active,
            adjustable: Vec::new(),
            sensitivity: field!(
                Spec::new("Sensitivity", "Multiplies every movement.", (0.01, 20.0), 0.05, 2),
                sensitivity
            ),
            axes,
            linked,
            link,
            tiles,
            parameters: adw::PreferencesGroup::new(),
            curve_fields: curve_fields(),
            cap_mode,
            lookup,
            gain,
            sections: sections(),
        };
        let editor = Rc::new(editor.built());
        editor.connect();
        editor.refresh();
        editor
    }

    fn built(mut self) -> Self {
        self.page.add(&self.header);
        let switch = adw::PreferencesGroup::new();
        switch.add(&self.active);
        self.page.add(&switch);

        let sensitivity = adw::PreferencesGroup::new();
        sensitivity.add(&self.sensitivity.row);

        let curve = adw::PreferencesGroup::builder().title("Curve").build();
        let modes = gtk::FlowBox::builder()
            .homogeneous(true)
            .min_children_per_line(2)
            .max_children_per_line(4)
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(6)
            .row_spacing(6)
            .build();
        for (index, (_, tile, overlay)) in self.tiles.iter().enumerate() {
            if index > 0 {
                tile.set_group(Some(&self.tiles[0].1));
            }
            modes.append(overlay);
        }
        let mut child = modes.first_child();
        while let Some(widget) = child {
            widget.set_focusable(false);
            child = widget.next_sibling();
        }
        let choices = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
        choices.append(&self.axes);
        choices.append(&modes);
        curve.add(&choices);

        let is_cap = |field: &&CurveField| field.field.spec.title.starts_with("Cap ");
        for field in self.curve_fields.iter().filter(|field| !is_cap(field)) {
            self.parameters.add(&field.field.row);
        }
        self.parameters.add(&self.cap_mode);
        for field in self.curve_fields.iter().filter(is_cap) {
            self.parameters.add(&field.field.row);
        }
        self.parameters.add(&self.lookup);
        self.parameters.add(&self.gain);

        let more = adw::PreferencesGroup::builder().title("More").build();
        for section in &self.sections {
            more.add(&section.row);
        }
        for group in [&sensitivity, &curve, &self.parameters, &more] {
            self.page.add(group);
        }
        self.adjustable = vec![sensitivity, curve, self.parameters.clone(), more];
        self
    }

    pub fn widget(&self) -> &adw::PreferencesPage {
        &self.page
    }

    /// Narrow windows show the graph at the top of the page, scrolling with it.
    pub fn set_header(&self, widget: Option<&gtk::Widget>) {
        if let Some(old) = self.header_widget.take() {
            self.header.remove(&old);
        }
        if let Some(widget) = widget {
            self.header.add(widget);
            self.header_widget.replace(Some(widget.clone()));
        }
        self.header.set_visible(widget.is_some());
    }

    fn profile(&self) -> std::cell::Ref<'_, Profile> {
        std::cell::Ref::map(self.config.borrow(), |config| config.profiles.current())
    }

    fn on<T: 'static>(self: &Rc<Self>, action: impl Fn(&Self, T) + 'static) -> impl Fn(T) + 'static {
        weak!(self, |editor, value| {
            if !editor.refreshing.get() {
                action(&editor, value);
            }
        })
    }

    fn connect(self: &Rc<Self>) {
        let active = self.on(|editor, active| (editor.active_changed)(active));
        self.active.connect_active_notify(move |row| active(row.is_active()));
        let write = self.sensitivity.write;
        let sensitivity = self.on(move |editor, value| editor.edit(|p| write(p, value)));
        self.sensitivity.row.connect_value_notify(move |row| sensitivity(row.value()));
        for field in self.sections.iter().flat_map(|section| &section.fields) {
            let write = field.write;
            let edit = self.on(move |editor, value| editor.edit(|p| write(p, value)));
            field.row.connect_value_notify(move |row| edit(row.value()));
        }
        for curve in &self.curve_fields {
            let write = curve.field.write;
            let edit = self.on(move |editor, value| editor.edit_args(|a| write(a, value)));
            curve.field.row.connect_value_notify(move |row| edit(row.value()));
        }
        for &(mode, ref tile, _) in &self.tiles {
            let select = self.on(move |editor, ()| editor.edit_args(|a| a.mode = mode));
            tile.connect_toggled(move |tile| {
                if tile.is_active() {
                    select(());
                }
            });
        }
        let cap = self.on(|editor, index: u32| {
            if let Some(&(cap_mode, _)) = CAP_MODES.get(index as usize) {
                editor.edit_args(|a| a.cap_mode = cap_mode);
            }
        });
        self.cap_mode.connect_selected_notify(move |row| cap(row.selected()));
        let gain = self.on(|editor, gain| editor.edit_args(|a| a.gain = gain));
        self.gain.connect_active_notify(move |row| gain(row.is_active()));
        let lookup = self.on(|editor, text: String| match parse_lookup(&text) {
            Some(points) => {
                editor.lookup.remove_css_class("error");
                editor.edit_args(|a| a.lookup_points = points);
            }
            None => editor.lookup.add_css_class("error"),
        });
        self.lookup.connect_apply(move |row| lookup(row.text().to_string()));
        let axes = self.on(|editor, name: String| {
            let separate = name != AXES[1];
            {
                let mut config = editor.config.borrow_mut();
                let profile = config.profiles.current_mut();
                if separate && profile.speed.whole && profile.accel_y == AccelArgs::default() {
                    profile.accel_y = profile.accel_x.clone();
                }
                profile.speed.whole = !separate;
            }
            editor.vertical.set(name == AXES[2]);
            editor.refresh();
            (editor.changed)();
        });
        self.axes.connect_active_name_notify(move |group| {
            if let Some(name) = group.active_name() {
                axes(name.to_string());
            }
        });
    }

    fn args<'a>(&self, profile: &'a Profile) -> &'a AccelArgs {
        if self.vertical.get() && !profile.speed.whole { &profile.accel_y } else { &profile.accel_x }
    }

    fn edit(&self, change: impl FnOnce(&mut Profile)) {
        change(self.config.borrow_mut().profiles.current_mut());
        self.update_visibility();
        (self.changed)();
    }

    fn edit_args(&self, change: impl FnOnce(&mut AccelArgs)) {
        let vertical = self.vertical.get();
        self.edit(|profile| {
            let args = if vertical && !profile.speed.whole { &mut profile.accel_y } else { &mut profile.accel_x };
            change(args);
        });
    }

    pub fn set_active(&self, active: bool) {
        self.refreshing.set(true);
        self.active.set_active(active);
        self.refreshing.set(false);
        for group in &self.adjustable {
            group.set_sensitive(active);
        }
    }

    fn update_visibility(&self) {
        let profile = self.profile();
        let separate = !profile.speed.whole;
        let args = self.args(&profile);
        for (mode, tile, _) in &self.tiles {
            if let Some(thumbnail) = tile.child().and_then(|content| content.first_child()) {
                if *mode == args.mode {
                    thumbnail.add_css_class("accent");
                } else {
                    thumbnail.remove_css_class("accent");
                }
            }
        }
        let mut any = false;
        for curve in &self.curve_fields {
            let shown = (curve.shown)(args);
            curve.field.row.set_visible(shown);
            any |= shown;
        }
        let gain = args.mode != Mode::NoAccel;
        self.gain.set_visible(gain);
        self.cap_mode.set_visible(has_cap(args));
        self.lookup.set_visible(args.mode == Mode::Lookup);
        self.parameters.set_visible(any || gain);
        for section in &self.sections {
            let changed: Vec<&Field<Profile>> = section.fields.iter().filter(|field| field.changed(&profile)).collect();
            let summary = match changed.as_slice() {
                [] => section.unchanged.to_owned(),
                [field] => format!("{} {}", field.spec.title, field.spec.format((field.read)(&profile))),
                fields => format!("{} changed", fields.len()),
            };
            section.row.set_subtitle(&summary);
            section.row.set_visible(!(section.shared_only && separate));
        }
    }

    pub fn refresh(&self) {
        self.refreshing.set(true);
        {
            let profile = self.profile();
            let separate = !profile.speed.whole;
            if !separate {
                self.vertical.set(false);
            }
            let axis = if !separate {
                AXES[1]
            } else if self.vertical.get() {
                AXES[2]
            } else {
                AXES[0]
            };
            self.axes.set_active_name(Some(axis));
            self.linked.set(!separate);
            self.link.queue_draw();
            self.sensitivity.row.set_value((self.sensitivity.read)(&profile));
            let args = self.args(&profile);
            for (mode, tile, _) in &self.tiles {
                if *mode == args.mode {
                    tile.set_active(true);
                }
            }
            for curve in &self.curve_fields {
                curve.field.row.set_value((curve.field.read)(args));
            }
            let cap = CAP_MODES.iter().position(|(mode, _)| *mode == args.cap_mode).unwrap_or(0);
            self.cap_mode.set_selected(cap as u32);
            self.gain.set_active(args.gain);
            let points: Vec<String> = args.lookup_points.iter().map(|[x, y]| format!("{x},{y}")).collect();
            self.lookup.set_text(&points.join("; "));
            self.lookup.remove_css_class("error");
            for field in self.sections.iter().flat_map(|section| &section.fields) {
                field.row.set_value((field.read)(&profile));
            }
        }
        self.update_visibility();
        self.refreshing.set(false);
    }
}
