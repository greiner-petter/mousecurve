//! The controls for the curve, in the sidebar. Everything applies as
//! you change it.

use super::controls::{self, ChoiceRow, NavRow, SliderRow, Spec, SwitchRow, TextRow};
use super::info::Info;
use crate::accel::{AccelArgs, CapMode, Mode, NORMALIZED_DPI, Profile};
use crate::config::Config;
use adw::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Changed = Rc<dyn Fn()>;

/// The space between the sidebar's sections.
const SECTION_GAP: i32 = 20;

/// A number in the curve's own settings, shown only for curves that use it.
struct CurveField {
    slider: Rc<SliderRow>,
    read: fn(&AccelArgs) -> f64,
    write: fn(&mut AccelArgs, f64),
    shown: fn(&AccelArgs) -> bool,
}

/// A number that applies to both directions, on one of the pages.
struct ProfileField {
    slider: Rc<SliderRow>,
    /// How the page's summary names it.
    name: &'static str,
    read: fn(&Profile) -> f64,
    write: fn(&mut Profile, f64),
}

fn has_cap(args: &AccelArgs) -> bool {
    matches!(args.mode, Mode::Classic | Mode::Power)
}

/// The curves in the order of their tiles, with their names and what they do.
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

fn mode_description(mode: Mode) -> &'static str {
    MODES.iter().find(|(m, ..)| *m == mode).map_or("", |(.., description)| description)
}

/// The shape a tile shows, as height over width, both from 0 to 1.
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

const CAP_MODES: [CapMode; 3] = [CapMode::Output, CapMode::Input, CapMode::InputOutput];

fn cap_mode_label(mode: CapMode) -> &'static str {
    match mode {
        CapMode::Output => "Sensitivity",
        CapMode::Input => "Speed",
        CapMode::InputOutput => "Both",
    }
}

impl CurveField {
    fn new(
        spec: Spec,
        read: fn(&AccelArgs) -> f64,
        write: fn(&mut AccelArgs, f64),
        shown: fn(&AccelArgs) -> bool,
    ) -> Self {
        Self { slider: SliderRow::new(spec, read(&AccelArgs::default())), read, write, shown }
    }
}

/// A curve field for the setting at `path`.
macro_rules! curve {
    ($spec:expr, $($path:ident).+, $shown:expr $(,)?) => {
        CurveField::new($spec, |a| a.$($path).+, |a, v| a.$($path).+ = v, $shown)
    };
}

/// A profile field for the setting at `path`.
macro_rules! profile {
    ($spec:expr, $($path:ident).+, $name:expr $(,)?) => {
        ProfileField::new($spec, |p| p.$($path).+, |p, v| p.$($path).+ = v, $name)
    };
}

fn curve_fields() -> Vec<CurveField> {
    vec![
        curve!(
            Spec::new("Acceleration", "How quickly sensitivity rises with speed.", (0.0005, 1.0), (0.0, 10.0))
                .log()
                .digits(4),
            acceleration,
            |a| a.mode == Mode::Classic,
        ),
        curve!(
            Spec::new(
                "Power",
                "The shape of the rise. 2 is a straight line, higher bends upward.",
                (1.0, 5.0),
                (1.0, 10.0),
            ),
            exponent_classic,
            |a| a.mode == Mode::Classic,
        ),
        curve!(
            Spec::new("Scale", "Higher reaches high sensitivity at lower speeds.", (0.01, 10.0), (0.0, 100.0))
                .log()
                .digits(3),
            scale,
            |a| a.mode == Mode::Power,
        ),
        curve!(
            Spec::new("Exponent", "How strongly speed raises sensitivity.", (0.0, 1.0), (0.0, 1.0)).digits(3),
            exponent_power,
            |a| a.mode == Mode::Power,
        ),
        curve!(
            Spec::new("Decay Rate", "How quickly sensitivity approaches the limit.", (0.005, 2.0), (0.0, 10.0))
                .log()
                .digits(3),
            decay_rate,
            |a| a.mode == Mode::Natural,
        ),
        curve!(
            Spec::new("Gamma", "How sharply sensitivity changes around the sync speed.", (0.1, 10.0), (0.0, 10.0))
                .log(),
            gamma,
            |a| a.mode == Mode::Synchronous,
        ),
        curve!(
            Spec::new("Smoothness", "0 is a hard step, 1 is fully gradual.", (0.0, 1.0), (0.0, 1.0)),
            smooth,
            |a| matches!(a.mode, Mode::Jump | Mode::Synchronous),
        ),
        curve!(
            Spec::new(
                "Growth Rate",
                "How sharply sensitivity changes around the midpoint.",
                (-5.0, 5.0),
                (-10.0, 10.0),
            ),
            growth_rate,
            |a| a.mode == Mode::Motivity,
        ),
        curve!(
            Spec::new(
                "Motivity",
                "The ratio between the highest and the lowest sensitivity.",
                (1.0, 10.0),
                (1.0, 100.0),
            )
            .log(),
            motivity,
            |a| matches!(a.mode, Mode::Synchronous | Mode::Motivity),
        ),
        curve!(
            Spec::new(
                "Sync Speed",
                "The speed where sensitivity is 1×, in counts per millisecond.",
                (0.5, 100.0),
                (0.0, 1000.0),
            )
            .log()
            .digits(1),
            sync_speed,
            |a| a.mode == Mode::Synchronous,
        ),
        curve!(
            Spec::new(
                "Midpoint",
                "The speed where sensitivity is 1×, in counts per millisecond.",
                (0.5, 100.0),
                (0.01, 1000.0),
            )
            .log()
            .digits(1),
            midpoint,
            |a| a.mode == Mode::Motivity,
        ),
        curve!(
            Spec::new(
                "Jump Speed",
                "Where sensitivity switches, in counts per millisecond.",
                (0.5, 100.0),
                (0.0, 1000.0),
            )
            .log()
            .digits(1),
            cap.x,
            |a| a.mode == Mode::Jump,
        ),
        curve!(
            Spec::new("Jump Sensitivity", "The sensitivity above the jump speed.", (0.1, 10.0), (0.0, 100.0)).log(),
            cap.y,
            |a| a.mode == Mode::Jump,
        ),
        curve!(
            Spec::new(
                "Speed Offset",
                "Below this speed nothing accelerates. In counts per millisecond.",
                (0.0, 50.0),
                (0.0, 1000.0),
            )
            .digits(1),
            input_offset,
            |a| matches!(a.mode, Mode::Classic | Mode::Natural),
        ),
        curve!(Spec::new("Limit", "The highest sensitivity.", (1.0, 5.0), (1.0, 100.0)), limit, |a| a.mode
            == Mode::Natural,),
        curve!(
            Spec::new("Sensitivity Offset", "Added to the sensitivity at every speed.", (0.0, 5.0), (0.0, 100.0)),
            output_offset,
            |a| a.mode == Mode::Power,
        ),
        curve!(
            Spec::new(
                "Cap Speed",
                "The speed where the curve stops rising, in counts per millisecond.",
                (0.5, 200.0),
                (0.0, 1000.0),
            )
            .log()
            .digits(1),
            cap.x,
            |a| has_cap(a) && a.cap_mode != CapMode::Output,
        ),
        curve!(
            Spec::new("Cap Sensitivity", "The highest sensitivity. 0 means no cap.", (0.0, 5.0), (0.0, 100.0)),
            cap.y,
            |a| has_cap(a) && a.cap_mode != CapMode::Input,
        ),
    ]
}

impl ProfileField {
    fn new(spec: Spec, read: fn(&Profile) -> f64, write: fn(&mut Profile, f64), name: &'static str) -> Self {
        Self { slider: SliderRow::new(spec, read(&Profile::default())), name, read, write }
    }
}

/// A page of settings behind a row at the bottom of the sidebar.
struct Page {
    title: &'static str,
    /// What the row says when nothing on the page differs from the default.
    unchanged: &'static str,
    /// Whether the page only applies while both directions share one curve.
    shared_only: bool,
    sections: Vec<(Option<&'static str>, Vec<ProfileField>)>,
}

impl Page {
    fn fields(&self) -> impl Iterator<Item = &ProfileField> {
        self.sections.iter().flat_map(|(_, fields)| fields)
    }
}

fn pages() -> Vec<Page> {
    let ratio = |title, info| Spec::new(title, info, (0.25, 4.0), (0.01, 100.0)).log().unit("×");
    let smoothing = |title, info| Spec::new(title, info, (0.0, 100.0), (0.0, 1000.0)).digits(1).unit(" ms");
    let weight = |title, info, low| Spec::new(title, info, (0.25, 4.0), (low, 100.0)).log().unit("×");
    let balance = vec![
        profile!(ratio("Vertical", "Vertical sensitivity relative to horizontal."), yx_ratio, "Vertical"),
        profile!(
            ratio("Left vs. Right", "Sensitivity when moving left, relative to right."),
            lr_ratio,
            "Left vs. right"
        ),
        profile!(ratio("Up vs. Down", "Sensitivity when moving up, relative to down."), ud_ratio, "Up vs. down"),
    ];
    let angle = vec![
        profile!(
            Spec::new("Rotation", "Turns all movement. Corrects a tilted grip.", (-30.0, 30.0), (-180.0, 180.0))
                .digits(1)
                .unit("°"),
            rotation_degrees,
            "Rotation",
        ),
        profile!(
            Spec::new(
                "Angle Snapping",
                "Movement within this many degrees of an axis snaps to it.",
                (0.0, 45.0),
                (0.0, 45.0)
            )
            .digits(1)
            .unit("°"),
            snap_degrees,
            "Angle snapping",
        ),
    ];
    let smooth = vec![
        profile!(
            smoothing("Speed", "Averages speed over time, as a half-life. 0 is off."),
            speed.input_smooth_halflife,
            "Speed",
        ),
        profile!(
            smoothing("Sensitivity", "Smooths changes in sensitivity, as a half-life. 0 is off."),
            speed.scale_smooth_halflife,
            "Sensitivity",
        ),
        profile!(
            smoothing("Pointer", "Smooths the pointer's movement, as a half-life. 0 is off."),
            speed.output_smooth_halflife,
            "Pointer",
        ),
    ];
    let limits = vec![
        profile!(
            Spec::new(
                "Minimum",
                "Slower movement counts as this speed, in counts per millisecond. Applies together with a maximum.",
                (0.0, 50.0),
                (0.0, 1000.0),
            )
            .digits(1),
            speed_min,
            "Minimum",
        ),
        profile!(
            Spec::new(
                "Maximum",
                "Faster movement counts as this speed, in counts per millisecond. 0 is off.",
                (0.0, 200.0),
                (0.0, 1000.0)
            )
            .digits(1),
            speed_max,
            "Maximum",
        ),
    ];
    let speed_weights = vec![
        profile!(weight("Horizontal", "How much horizontal motion counts toward speed.", 0.01), domain_weights.x, "Horizontal speed"),
        profile!(weight("Vertical", "How much vertical motion counts toward speed.", 0.01), domain_weights.y, "Vertical speed"),
        profile!(
            Spec::new(
                "Distance Norm",
                "How horizontal and vertical motion combine into speed. 2 is straight-line distance, higher favors the faster axis.",
                (1.0, 8.0),
                (0.1, 64.0),
            )
            .digits(1),
            speed.lp_norm,
            "Distance norm",
        ),
    ];
    let acceleration = vec![
        profile!(
            weight("Horizontal", "How much acceleration horizontal motion gets.", 0.0),
            range_weights.x,
            "Horizontal acceleration"
        ),
        profile!(
            weight("Vertical", "How much acceleration vertical motion gets.", 0.0),
            range_weights.y,
            "Vertical acceleration"
        ),
    ];
    let page = |title, unchanged, shared_only, sections| Page { title, unchanged, shared_only, sections };
    vec![
        page("Direction", "Default", false, vec![(Some("Balance"), balance), (Some("Angle"), angle)]),
        page("Smoothing", "Off", false, vec![(None, smooth)]),
        page("Speed Limits", "None", false, vec![(None, limits)]),
        page("Anisotropy", "Default", true, vec![(Some("Speed"), speed_weights), (Some("Acceleration"), acceleration)]),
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

/// One of the Horizontal / Vertical buttons: a dot in the curve's color and
/// its name.
fn axis_button(name: &str, class: &str) -> gtk::ToggleButton {
    let content = gtk::Box::builder().spacing(7).halign(gtk::Align::Center).build();
    content.append(&gtk::Label::builder().label("●").css_classes(["curve-dot", class]).build());
    content.append(&gtk::Label::new(Some(name)));
    gtk::ToggleButton::builder().child(&content).hexpand(true).build()
}

/// Two chain links: joined while the curves are linked, apart once split.
fn link_icon() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().content_width(16).content_height(16).build();
    area.set_draw_func(|area, cr, width, height| {
        let linked = area.parent().and_downcast::<gtk::ToggleButton>().is_some_and(|button| button.is_active());
        cr.set_source_color(&area.color());
        cr.translate(f64::from(width) / 2.0, f64::from(height) / 2.0);
        cr.rotate(-std::f64::consts::FRAC_PI_4);
        cr.set_line_width(1.7);
        let (length, thickness) = (8.0, 5.0);
        let offset = if linked { 3.0 } else { 5.0 };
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

/// The sidebar's column: 20px between sections, 10px within them.
fn column() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(SECTION_GAP)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(6)
        .margin_end(12)
        .build()
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(child).build()
}

fn build_page(page: &Page) -> adw::NavigationPage {
    let content = column();
    let back = gtk::Button::builder()
        .action_name("navigation.pop")
        .halign(gtk::Align::Start)
        .css_classes(["flat", "back-button"])
        .build();
    let label = gtk::Box::builder().spacing(8).build();
    label.append(&gtk::Image::from_icon_name("go-previous-symbolic"));
    label.append(&gtk::Label::new(Some(page.title)));
    back.set_child(Some(&label));
    content.append(&back);
    for (heading, fields) in &page.sections {
        let section = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(controls::GAP).build();
        if let Some(heading) = heading {
            section.append(&controls::section_title(heading));
        }
        let list = controls::boxed_list();
        for field in fields {
            list.append(&field.slider.row);
        }
        section.append(&list);
        content.append(&section);
    }
    adw::NavigationPage::builder().title(page.title).child(&scrolled(&content)).build()
}

pub struct Editor {
    root: adw::NavigationView,
    content: gtk::Box,
    header: RefCell<Option<gtk::Widget>>,
    config: Rc<RefCell<Config>>,
    changed: Changed,
    refreshing: Cell<bool>,
    /// Whether the controls edit the vertical curve rather than the
    /// horizontal or shared one.
    vertical: Cell<bool>,
    sensitivity: Rc<SliderRow>,
    link: gtk::ToggleButton,
    horizontal_tab: gtk::ToggleButton,
    vertical_tab: gtk::ToggleButton,
    curve_info: Info,
    tiles: Vec<(Mode, gtk::ToggleButton)>,
    problem: gtk::Label,
    curve_list: gtk::ListBox,
    curve_fields: Vec<CurveField>,
    cap_mode: Rc<ChoiceRow>,
    lookup: Rc<TextRow>,
    gain: Rc<SwitchRow>,
    pages: Vec<Page>,
    page_rows: Vec<NavRow>,
}

impl Editor {
    /// The curve, out of the shared settings.
    fn profile(&self) -> std::cell::Ref<'_, Profile> {
        std::cell::Ref::map(self.config.borrow(), |config| &config.curve)
    }

    fn profile_mut(&self) -> std::cell::RefMut<'_, Profile> {
        std::cell::RefMut::map(self.config.borrow_mut(), |config| &mut config.curve)
    }

    pub fn new(config: Rc<RefCell<Config>>, changed: Changed) -> Rc<Self> {
        let pages = pages();
        let caps: Vec<&str> = CAP_MODES.iter().map(|m| cap_mode_label(*m)).collect();
        let defaults = AccelArgs::default();
        let default_cap = CAP_MODES.iter().position(|m| *m == defaults.cap_mode).unwrap_or(0) as u32;
        let page_rows = pages.iter().map(|page| NavRow::new(page.title)).collect();
        let editor = Rc::new(Self {
            root: adw::NavigationView::new(),
            content: column(),
            header: RefCell::new(None),
            config,
            changed,
            refreshing: Cell::new(false),
            vertical: Cell::new(false),
            sensitivity: SliderRow::new(
                Spec::new("Sensitivity", "Multiplies every movement.", (0.1, 5.0), (0.01, 20.0)).log(),
                Profile::default().output_dpi / NORMALIZED_DPI,
            ),
            link: gtk::ToggleButton::builder().child(&link_icon()).css_classes(["link-toggle"]).build(),
            horizontal_tab: axis_button("Horizontal", "horizontal"),
            vertical_tab: axis_button("Vertical", "vertical"),
            curve_info: Info::new(""),
            tiles: MODES
                .iter()
                .map(|&(mode, label, description)| {
                    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).build();
                    content.append(&mode_thumbnail(mode));
                    content.append(&gtk::Label::new(Some(label)));
                    let tile = gtk::ToggleButton::builder()
                        .child(&content)
                        .tooltip_text(description)
                        .hexpand(true)
                        .css_classes(["curve-tile"])
                        .build();
                    (mode, tile)
                })
                .collect(),
            problem: gtk::Label::builder()
                .wrap(true)
                .xalign(0.0)
                .visible(false)
                .margin_start(4)
                .css_classes(["error", "caption"])
                .build(),
            curve_list: controls::boxed_list(),
            curve_fields: curve_fields(),
            cap_mode: ChoiceRow::new("Cap", "Limit the curve by sensitivity, by speed, or both.", &caps, default_cap),
            lookup: TextRow::new(
                "Points",
                "Pairs of speed and sensitivity, separated by semicolons. For example: 1,1; 10,2",
                "1,1; 10,2",
            ),
            gain: SwitchRow::new(
                "Gain",
                "Applies the curve to how output speed changes rather than to sensitivity directly. Gives smoother curves.",
                defaults.gain,
            ),
            pages,
            page_rows,
        });
        editor.build();
        editor.refresh();
        editor
    }

    /// The sidebar.
    pub fn widget(&self) -> &adw::NavigationView {
        &self.root
    }

    /// Puts `widget` above the controls, scrolling with them, or takes it
    /// out again with `None`.
    pub fn set_header(&self, widget: Option<&gtk::Widget>) {
        if let Some(old) = self.header.take() {
            self.content.remove(&old);
        }
        if let Some(widget) = widget {
            self.content.prepend(widget);
            self.header.replace(Some(widget.clone()));
        }
        // Alone in the window, the column gets even margins.
        self.content.set_margin_start(if widget.is_some() { 12 } else { 6 });
    }

    fn build(self: &Rc<Self>) {
        let sensitivity = controls::boxed_list();
        sensitivity.append(&self.sensitivity.row);
        self.content.append(&sensitivity);

        let curve = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(controls::GAP)
            .css_classes(["curve-section"])
            .build();
        let heading = gtk::Box::builder().spacing(6).build();
        heading.append(&controls::section_title("Curve"));
        heading.append(&self.curve_info.button);
        curve.append(&heading);

        let axes = gtk::Box::builder().css_classes(["segmented"]).build();
        axes.append(&self.horizontal_tab);
        axes.append(&self.link);
        axes.append(&self.vertical_tab);
        curve.append(&axes);

        let tiles = gtk::Grid::builder().column_spacing(6).row_spacing(6).column_homogeneous(true).build();
        for (index, (_, tile)) in self.tiles.iter().enumerate() {
            if index > 0 {
                tile.set_group(Some(&self.tiles[0].1));
            }
            tiles.attach(tile, (index % 4) as i32, (index / 4) as i32, 1, 1);
        }
        curve.append(&tiles);
        curve.append(&self.problem);

        let is_cap = |field: &&CurveField| field.slider.spec.title.starts_with("Cap ");
        for field in self.curve_fields.iter().filter(|f| !is_cap(f)) {
            self.curve_list.append(&field.slider.row);
        }
        self.curve_list.append(&self.cap_mode.row);
        for field in self.curve_fields.iter().filter(is_cap) {
            self.curve_list.append(&field.slider.row);
        }
        self.curve_list.append(&self.lookup.row);
        self.curve_list.append(&self.gain.row);
        curve.append(&self.curve_list);
        self.content.append(&curve);

        let more = controls::boxed_list();
        let pages: Vec<adw::NavigationPage> = self.pages.iter().map(build_page).collect();
        for row in &self.page_rows {
            more.append(&row.row);
        }
        let navigation = self.root.clone();
        more.connect_row_activated(move |_, row| {
            if let Some(page) = pages.get(row.index() as usize) {
                navigation.push(page);
            }
        });
        self.content.append(&more);

        let page =
            adw::NavigationPage::builder().title("Controls").tag("controls").child(&scrolled(&self.content)).build();
        self.root.add(&page);
        self.connect();
    }

    /// A callback that runs `action` on the editor while it exists.
    fn on<T>(self: &Rc<Self>, action: impl Fn(&Self, T) + 'static) -> impl Fn(T) + 'static {
        let weak = Rc::downgrade(self);
        move |value| {
            if let Some(editor) = weak.upgrade() {
                action(&editor, value);
            }
        }
    }

    fn connect(self: &Rc<Self>) {
        self.sensitivity
            .connect_changed(self.on(|editor, value| editor.edit(|p| p.output_dpi = value * NORMALIZED_DPI)));
        for field in self.pages.iter().flat_map(Page::fields) {
            let write = field.write;
            field.slider.connect_changed(self.on(move |editor, value| editor.edit(|p| write(p, value))));
        }
        for field in &self.curve_fields {
            let write = field.write;
            field.slider.connect_changed(self.on(move |editor, value| editor.edit_args(|a| write(a, value))));
        }
        for &(mode, ref tile) in &self.tiles {
            let select = self.on(move |editor, ()| editor.edit_args(|a| a.mode = mode));
            tile.connect_toggled(move |tile| {
                if tile.is_active() {
                    select(());
                }
            });
        }
        self.cap_mode.connect_changed(self.on(|editor, selected: u32| {
            if let Some(&mode) = CAP_MODES.get(selected as usize) {
                editor.edit_args(|a| a.cap_mode = mode);
            }
        }));
        self.gain.connect_changed(self.on(|editor, active| editor.edit_args(|a| a.gain = active)));
        self.lookup.connect_apply(self.on(|editor, text: String| {
            let points = parse_lookup(&text);
            editor.lookup.set_error(points.is_none());
            if let Some(points) = points {
                editor.edit_args(|a| a.lookup_points = points);
            }
        }));
        self.link.connect_toggled(|link| {
            if let Some(icon) = link.child() {
                // The theme's own accent class, so the drawing gets the
                // accent color whatever the libadwaita version.
                if link.is_active() {
                    icon.add_css_class("accent");
                } else {
                    icon.remove_css_class("accent");
                }
                icon.queue_draw();
            }
        });
        let link = self.on(|editor, linked: bool| {
            if editor.refreshing.get() {
                return;
            }
            {
                let mut profile = editor.profile_mut();
                profile.speed.whole = linked;
                // Start the vertical curve as a copy of the horizontal one.
                if !linked && profile.accel_y == AccelArgs::default() {
                    profile.accel_y = profile.accel_x.clone();
                }
            }
            editor.vertical.set(false);
            editor.refresh();
            (editor.changed)();
        });
        self.link.connect_toggled(move |button| link(button.is_active()));
        for (tab, vertical) in [(&self.horizontal_tab, false), (&self.vertical_tab, true)] {
            let select = self.on(move |editor, ()| {
                if !editor.refreshing.get() {
                    editor.vertical.set(vertical);
                    editor.refresh();
                }
            });
            tab.connect_toggled(move |_| select(()));
        }
    }

    /// The curve the controls edit.
    fn args<'a>(&self, profile: &'a Profile) -> &'a AccelArgs {
        if self.vertical.get() && !profile.speed.whole { &profile.accel_y } else { &profile.accel_x }
    }

    fn args_mut<'a>(&self, profile: &'a mut Profile) -> &'a mut AccelArgs {
        if self.vertical.get() && !profile.speed.whole { &mut profile.accel_y } else { &mut profile.accel_x }
    }

    /// Changes the curve, unless the change comes from loading it.
    fn edit(&self, change: impl FnOnce(&mut Profile)) {
        if !self.refreshing.get() {
            change(&mut self.profile_mut());
            self.update_visibility();
            (self.changed)();
        }
    }

    fn edit_args(&self, change: impl FnOnce(&mut AccelArgs)) {
        self.edit(|profile| change(self.args_mut(profile)));
    }

    /// Shows a problem with the curve under the curve picker.
    pub fn show_problem(&self, problem: Option<&str>) {
        self.problem.set_label(problem.unwrap_or_default());
        self.problem.set_visible(problem.is_some());
    }

    fn update_visibility(&self) {
        let profile = self.profile();
        let separate = !profile.speed.whole;
        let args = self.args(&profile);
        self.curve_info.set_text(mode_description(args.mode));
        // The selected tile's drawing takes the accent color through the
        // theme's own class; split, the curve colors come from the styles.
        for (mode, tile) in &self.tiles {
            if let Some(thumbnail) = tile.child().and_then(|content| content.first_child()) {
                if *mode == args.mode && !separate {
                    thumbnail.add_css_class("accent");
                } else {
                    thumbnail.remove_css_class("accent");
                }
            }
        }
        let mut any = false;
        for field in &self.curve_fields {
            let shown = (field.shown)(args);
            field.slider.row.set_visible(shown);
            any |= shown;
        }
        let gain = args.mode != Mode::NoAccel;
        self.gain.row.set_visible(gain);
        self.cap_mode.row.set_visible(has_cap(args));
        self.lookup.row.set_visible(args.mode == Mode::Lookup);
        self.curve_list.set_visible(any || gain);

        // Split, the controls take the color of the curve they edit.
        self.root.remove_css_class("split-h");
        self.root.remove_css_class("split-v");
        if separate {
            self.root.add_css_class(if self.vertical.get() { "split-v" } else { "split-h" });
        }
        self.link.set_tooltip_text(Some(if separate {
            "Use one curve for both directions"
        } else {
            "Give vertical motion its own curve"
        }));

        for (page, row) in self.pages.iter().zip(&self.page_rows) {
            let changed: Vec<&ProfileField> = page.fields().filter(|field| field.slider.is_changed()).collect();
            let subtitle = match changed.as_slice() {
                [] => page.unchanged.to_owned(),
                [field] => format!("{} {}", field.name, field.slider.spec.format(field.slider.value())),
                fields => format!("{} changed", fields.len()),
            };
            row.set_summary(&subtitle, !changed.is_empty());
            row.row.set_visible(!(page.shared_only && separate));
        }
    }

    /// Loads the curve's values into the controls.
    pub fn refresh(&self) {
        self.refreshing.set(true);
        {
            let profile = self.profile();
            let separate = !profile.speed.whole;
            if !separate {
                self.vertical.set(false);
            }
            self.link.set_active(!separate);
            self.horizontal_tab.set_sensitive(separate);
            self.vertical_tab.set_sensitive(separate);
            self.horizontal_tab.set_active(separate && !self.vertical.get());
            self.vertical_tab.set_active(separate && self.vertical.get());
            self.sensitivity.set_value(profile.output_dpi / NORMALIZED_DPI);
            let args = self.args(&profile);
            for (mode, tile) in &self.tiles {
                if *mode == args.mode {
                    tile.set_active(true);
                }
            }
            for field in &self.curve_fields {
                field.slider.set_value((field.read)(args));
            }
            self.cap_mode.set_selected(CAP_MODES.iter().position(|m| *m == args.cap_mode).unwrap_or(0) as u32);
            self.gain.set_active(args.gain);
            self.lookup.set_text(&lookup_text(&args.lookup_points));
            for field in self.pages.iter().flat_map(Page::fields) {
                field.slider.set_value((field.read)(&profile));
            }
        }
        self.update_visibility();
        self.refreshing.set(false);
    }
}
