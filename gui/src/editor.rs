use super::fields::{
    CurveField, Field, Section, cap_fields, cap_sensitivity_used, cap_speed_used, curve_fields, has_cap, sections,
    sensitivity,
};
use super::points::{Change, Points, speed_bounds};
use adw::prelude::*;
use mousecurve_core::accel::{AccelArgs, Axis, CapMode, Mode, Profile, Vec2};
use mousecurve_core::config::Config;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Changed = Rc<dyn Fn()>;

const MODES: [(Mode, &str, &str); 8] = [
    (Mode::NoAccel, "Off", "The same sensitivity at every speed."),
    (Mode::Classic, "Classic", "Rises steadily the faster you move."),
    (Mode::Natural, "Natural", "Rises quickly, then levels off at a limit."),
    (Mode::Synchronous, "Synchronous", "Slower below the sync speed, faster above it."),
    (Mode::Power, "Power", "Follows a power of your speed."),
    (Mode::Jump, "Jump", "Switches to another sensitivity at a set speed."),
    (Mode::Lookup, "Lookup", "Follows the points you set."),
    (Mode::Motivity, "Motivity", "The older form of Synchronous, with its original settings."),
];

const CAPS: [(Option<CapMode>, &str); 4] = [
    (None, "None"),
    (Some(CapMode::Output), "Sensitivity"),
    (Some(CapMode::Input), "Speed"),
    (Some(CapMode::InputOutput), "Both"),
];

const HORIZONTAL: &str = "horizontal";
const LINKED: &str = "linked";
const VERTICAL: &str = "vertical";

const SENSITIVITY: &str = "sensitivity";
const GAIN: &str = "gain";

const MORE: &str = "more";

/// The navigation view would cut off the shadows of cards at its edge.
pub const SHADOW: i32 = 3;

/// Speeds and the sensitivity there.
const FIRST_POINTS: [[f64; 2]; 3] = [[5.0, 1.0], [15.0, 1.2], [30.0, 1.5]];
const NEXT_POINT: f64 = 5.0;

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

fn cap(args: &AccelArgs) -> Option<CapMode> {
    (cap_speed_used(args) || cap_sensitivity_used(args)).then_some(args.cap_mode)
}

fn set_cap(args: &mut AccelArgs, mode: Option<CapMode>) {
    let defaults = AccelArgs::default();
    args.cap_mode = mode.unwrap_or(CapMode::Output);
    if mode.is_none() {
        args.cap.y = 0.0;
        return;
    }
    args.cap = Vec2::new(
        if args.cap.x > 0.0 { args.cap.x } else { defaults.cap.x },
        if args.cap.y > 0.0 { args.cap.y } else { defaults.cap.y },
    );
}

fn set_mode(args: &mut AccelArgs, mode: Mode) {
    args.mode = mode;
    if mode == Mode::Jump && args.cap.y <= 0.0 {
        args.cap.y = AccelArgs::default().cap.y;
    }
    if mode == Mode::Lookup && args.lookup_points.is_empty() {
        args.lookup_points = FIRST_POINTS.map(|[x, y]| [x, if args.gain { x * y } else { y }]).to_vec();
    }
}

/// A lookup curve's points are output speeds with gain and sensitivities without; they keep their place.
fn set_gain(args: &mut AccelArgs, gain: bool) {
    if args.gain != gain {
        for [speed, value] in &mut args.lookup_points {
            *value = if gain { *value * *speed } else { *value / *speed };
        }
    }
    args.gain = gain;
}

fn change_points(args: &mut AccelArgs, change: Change) {
    let gain = args.gain;
    let points = &mut args.lookup_points;
    match change {
        Change::Speed(index, speed) => points[index][0] = speed,
        Change::Value(index, value) => points[index][1] = value,
        Change::Remove(index) => drop(points.remove(index)),
        Change::Add => {
            let Some(&[speed, value]) = points.last() else { return };
            let next = speed + NEXT_POINT;
            points.push([next, if gain { value / speed * next } else { value }]);
        }
    }
}

fn page(children: &[&gtk::Widget]) -> gtk::Box {
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build();
    page.set_margin_top(SHADOW);
    page.set_margin_bottom(SHADOW);
    page.set_margin_start(SHADOW);
    page.set_margin_end(SHADOW);
    for child in children {
        page.append(*child);
    }
    page
}

/// Each page starts at its top, wherever the one before was scrolled to.
fn scroll_to_top(pages: &adw::NavigationView) {
    let Some(scroller) = pages.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>()
    else {
        return;
    };
    if let Some(top) = pages.compute_point(&scroller, &gtk::graphene::Point::zero())
        && top.y() < 0.0
    {
        let scrolled = scroller.vadjustment();
        scrolled.set_value(scrolled.value() + f64::from(top.y()));
    }
}

pub struct Editor {
    pages: adw::NavigationView,
    config: Rc<RefCell<Config>>,
    /// Which curve is shown while the directions have curves of their own.
    axis: Rc<Cell<Axis>>,
    changed: Changed,
    refreshing: Cell<bool>,
    sensitivity: Field<Profile>,
    axes: adw::ToggleGroup,
    linked: Rc<Cell<bool>>,
    link: gtk::DrawingArea,
    tiles: Vec<(Mode, gtk::ToggleButton)>,
    description: gtk::Label,
    settings: adw::PreferencesGroup,
    curve_fields: Vec<CurveField>,
    cap: adw::ComboRow,
    applies_to: adw::ToggleGroup,
    gain: adw::Toggle,
    points: Points,
    more: adw::ActionRow,
    sections: Vec<Section>,
}

impl Editor {
    pub fn new(config: Rc<RefCell<Config>>, axis: Rc<Cell<Axis>>, changed: Changed) -> Rc<Self> {
        let editor = Rc::new_cyclic(|weak: &std::rc::Weak<Self>| {
            let weak = weak.clone();
            let points = Points::new(Rc::new(move |change| {
                if let Some(editor) = weak.upgrade().filter(|editor| !editor.refreshing.get()) {
                    editor.edit_args(|args| change_points(args, change));
                }
            }));
            Self::build(config, axis, changed, points)
        });
        editor.connect();
        editor.refresh();
        editor
    }

    fn build(config: Rc<RefCell<Config>>, axis: Rc<Cell<Axis>>, changed: Changed, points: Points) -> Self {
        let sensitivity = sensitivity();
        let sensitivity_group = adw::PreferencesGroup::new();
        sensitivity_group.add(&sensitivity.row.row);

        let linked = Rc::new(Cell::new(true));
        let link = link_icon(Rc::clone(&linked));
        let axes = adw::ToggleGroup::builder().valign(gtk::Align::Center).build();
        axes.add(adw::Toggle::builder().name(HORIZONTAL).label("Horizontal").build());
        axes.add(adw::Toggle::builder().name(LINKED).child(&link).tooltip("One curve for both directions").build());
        axes.add(adw::Toggle::builder().name(VERTICAL).label("Vertical").build());

        let (tiles, tile_grid) = Self::tiles();
        let description = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label"]).build();
        let choices = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(9).build();
        choices.append(&tile_grid);
        choices.append(&description);
        let curve = adw::PreferencesGroup::builder().title("Curve").header_suffix(&axes).build();
        curve.add(&choices);

        let settings = adw::PreferencesGroup::new();
        let mut curve_fields = curve_fields();
        for curve in &curve_fields {
            settings.add(&curve.field.row.row);
        }
        let cap = adw::ComboRow::builder()
            .title("Cap by")
            .tooltip_text("Limits the curve by sensitivity, by speed, or both.")
            .model(&gtk::StringList::new(&CAPS.map(|(_, label)| label)))
            .build();
        settings.add(&cap);
        let cap_fields = cap_fields();
        for cap in &cap_fields {
            settings.add(&cap.field.row.row);
        }
        curve_fields.extend(cap_fields);
        let applies_to = adw::ToggleGroup::builder().valign(gtk::Align::Center).build();
        applies_to.add(adw::Toggle::builder().name(SENSITIVITY).label("Sensitivity").build());
        let gain = adw::Toggle::builder().name(GAIN).label("Gain").build();
        applies_to.add(gain.clone());
        let applies_to_row = adw::ActionRow::builder()
            .title("Applies to")
            .tooltip_text("Gain is how much the pointer speeds up when your hand does. Shaping it feels smoother.")
            .build();
        applies_to_row.add_suffix(&applies_to);
        settings.add(&applies_to_row);

        let more = adw::ActionRow::builder().title("More Settings").activatable(true).build();
        more.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let more_group = adw::PreferencesGroup::new();
        more_group.add(&more);

        let sections = sections();
        let section_groups: Vec<&gtk::Widget> = sections.iter().map(|section| section.group.upcast_ref()).collect();
        let more_page = adw::ToolbarView::builder().content(&page(&section_groups)).build();
        let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
        more_page.add_top_bar(&header);

        let main = page(&[
            sensitivity_group.upcast_ref(),
            curve.upcast_ref(),
            settings.upcast_ref(),
            points.group.upcast_ref(),
            more_group.upcast_ref(),
        ]);
        let pages = adw::NavigationView::builder().vhomogeneous(false).build();
        pages.add(&adw::NavigationPage::new(&main, "Curve"));
        pages.add(&adw::NavigationPage::with_tag(&more_page, "More Settings", MORE));

        Self {
            pages,
            config,
            axis,
            changed,
            refreshing: Cell::new(false),
            sensitivity,
            axes,
            linked,
            link,
            tiles,
            description,
            settings,
            curve_fields,
            cap,
            applies_to,
            gain,
            points,
            more,
            sections,
        }
    }

    fn tiles() -> (Vec<(Mode, gtk::ToggleButton)>, gtk::FlowBox) {
        let grid = gtk::FlowBox::builder()
            .homogeneous(true)
            .min_children_per_line(3)
            .max_children_per_line(4)
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(6)
            .row_spacing(6)
            .build();
        let mut tiles: Vec<(Mode, gtk::ToggleButton)> = Vec::new();
        for (mode, label, _) in MODES {
            let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).build();
            content.append(&mode_thumbnail(mode));
            content.append(&gtk::Label::builder().label(label).css_classes(["caption-heading"]).build());
            let tile = gtk::ToggleButton::builder().child(&content).build();
            tile.set_group(tiles.first().map(|(_, first)| first));
            grid.append(&tile);
            // The grid's own cells would be a second stop for the keyboard before each button.
            if let Some(cell) = tile.parent() {
                cell.set_focusable(false);
            }
            tiles.push((mode, tile));
        }
        (tiles, grid)
    }

    pub fn widget(&self) -> &adw::NavigationView {
        &self.pages
    }

    /// Narrow windows have room only for the numbers.
    pub fn show_sliders(&self, visible: bool) {
        let curve = self.curve_fields.iter().map(|curve| &curve.field.row);
        let profile = self.sections.iter().flat_map(|section| &section.fields).chain([&self.sensitivity]);
        for row in curve.chain(profile.map(|field| &field.row)) {
            row.show_slider(visible);
        }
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
        for field in self.sections.iter().flat_map(|section| &section.fields).chain([&self.sensitivity]) {
            let write = field.write;
            field.row.connect_changed(self.on(move |editor, value| editor.edit(|p| write(p, value))));
        }
        for curve in &self.curve_fields {
            let write = curve.field.write;
            curve.field.row.connect_changed(self.on(move |editor, value| editor.edit_args(|a| write(a, value))));
        }
        for &(mode, ref tile) in &self.tiles {
            let select = self.on(move |editor, ()| editor.edit_args(|args| set_mode(args, mode)));
            tile.connect_toggled(move |tile| {
                if tile.is_active() {
                    select(());
                }
            });
        }
        let cap = self.on(|editor, index: u32| {
            if let Some(&(mode, _)) = CAPS.get(index as usize) {
                editor.edit_args(|args| set_cap(args, mode));
            }
        });
        self.cap.connect_selected_notify(move |row| cap(row.selected()));
        let gain = self.on(|editor, gain| editor.edit_args(|args| set_gain(args, gain)));
        self.applies_to.connect_active_name_notify(move |group| gain(group.active_name().as_deref() == Some(GAIN)));
        let axes = self.on(|editor, name: String| editor.choose_axis(&name));
        self.axes.connect_active_name_notify(move |group| {
            if let Some(name) = group.active_name() {
                axes(name.to_string());
            }
        });
        self.more.connect_activated(weak!(self, |editor, _| {
            editor.pages.push_by_tag(MORE);
        }));
        self.pages.connect_visible_page_notify(scroll_to_top);
    }

    fn choose_axis(&self, name: &str) {
        let linked = name == LINKED;
        self.axis.set(if name == VERTICAL { Axis::Y } else { Axis::X });
        self.edit(|profile| {
            if !linked && profile.speed.whole && profile.accel_y == AccelArgs::default() {
                profile.accel_y = profile.accel_x.clone();
            }
            profile.speed.whole = linked;
        });
    }

    fn args<'a>(&self, profile: &'a Profile) -> &'a AccelArgs {
        match self.axis.get() {
            Axis::X => &profile.accel_x,
            Axis::Y => &profile.accel_y,
        }
    }

    fn edit(&self, change: impl FnOnce(&mut Profile)) {
        change(self.config.borrow_mut().profiles.current_mut());
        self.refresh();
        (self.changed)();
    }

    fn edit_args(&self, change: impl FnOnce(&mut AccelArgs)) {
        let axis = self.axis.get();
        self.edit(|profile| {
            change(match axis {
                Axis::X => &mut profile.accel_x,
                Axis::Y => &mut profile.accel_y,
            });
        });
    }

    /// Takes a speed and the sensitivity there.
    pub fn move_point(&self, index: usize, speed: f64, sensitivity: f64) {
        self.edit_args(|args| {
            let (low, high) = speed_bounds(&args.lookup_points, index);
            let round = |value: f64, scale: f64| (value * scale).round() / scale;
            let speed = round(speed.clamp(low, high), 10.0);
            args.lookup_points[index] =
                [speed, round(if args.gain { sensitivity * speed } else { sensitivity }, 100.0)];
        });
    }

    pub fn refresh(&self) {
        self.refreshing.set(true);
        self.show(&self.profile());
        self.refreshing.set(false);
    }

    fn show(&self, profile: &Profile) {
        let linked = profile.speed.whole;
        if linked {
            self.axis.set(Axis::X);
        }
        self.axes.set_active_name(Some(match (linked, self.axis.get()) {
            (true, _) => LINKED,
            (false, Axis::X) => HORIZONTAL,
            (false, Axis::Y) => VERTICAL,
        }));
        self.linked.set(linked);
        self.link.queue_draw();
        self.sensitivity.show(profile);

        let args = self.args(profile);
        for (mode, tile) in &self.tiles {
            let chosen = *mode == args.mode;
            if chosen {
                tile.set_active(true);
            }
            if let Some(thumbnail) = tile.child().and_then(|content| content.first_child()) {
                if chosen { thumbnail.add_css_class("accent") } else { thumbnail.remove_css_class("accent") }
            }
        }
        let description = MODES.iter().find(|(mode, ..)| *mode == args.mode).map_or("", |(.., text)| text);
        self.description.set_label(description);

        self.settings.set_visible(args.mode != Mode::NoAccel);
        for curve in &self.curve_fields {
            let shown = (curve.shown)(args);
            curve.field.row.row.set_visible(shown);
            if shown {
                curve.field.show(args);
            }
        }
        self.cap.set_visible(has_cap(args));
        let chosen = CAPS.iter().position(|(mode, _)| *mode == cap(args)).unwrap_or(0);
        self.cap.set_selected(chosen as u32);
        let lookup = args.mode == Mode::Lookup;
        self.gain.set_label(Some(if lookup { "Output Speed" } else { "Gain" }));
        self.applies_to.set_active_name(Some(if args.gain { GAIN } else { SENSITIVITY }));
        self.points.group.set_visible(lookup);
        self.points.show(if lookup { &args.lookup_points } else { &[] }, args.gain);

        for section in &self.sections {
            section.group.set_visible(linked || !section.linked_only);
            for field in &section.fields {
                field.show(profile);
            }
        }
        let shown = self.sections.iter().filter(|section| linked || !section.linked_only);
        let changed = shown.flat_map(|section| &section.fields).filter(|field| field.changed(profile)).count();
        self.more.set_subtitle(&match changed {
            0 => "Direction, smoothing, speed limits".to_owned(),
            1 => "1 changed".to_owned(),
            count => format!("{count} changed"),
        });
    }
}
