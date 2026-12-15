//! The curve, with a dot that follows the mouse while it moves.

use gtk::cairo::Context;
use gtk::glib;
use gtk::prelude::*;
use mousecurve::accel::{Axis, CurvePoint, Profile, sample_curve};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Sensitivity,
    Velocity,
    Gain,
}

impl View {
    const ALL: [View; 3] = [View::Sensitivity, View::Velocity, View::Gain];

    fn label(self) -> &'static str {
        match self {
            View::Sensitivity => "Sensitivity",
            View::Velocity => "Output Speed",
            View::Gain => "Gain",
        }
    }

    fn tooltip(self) -> &'static str {
        match self {
            View::Sensitivity => "How much each movement is multiplied",
            View::Velocity => "How fast the pointer moves for a given hand speed",
            View::Gain => "How much the pointer speeds up when your hand speeds up",
        }
    }

    fn value(self, point: &CurvePoint) -> f64 {
        match self {
            View::Sensitivity => point.sensitivity,
            View::Velocity => point.output_speed,
            View::Gain => point.gain,
        }
    }
}

const SAMPLES: u32 = 240;
const DEFAULT_SPEED_RANGE: f64 = 40.0;
const MARGIN_LEFT: f64 = 48.0;
const MARGIN_BOTTOM: f64 = 44.0;
const MARGIN_TOP: f64 = 12.0;
const MARGIN_RIGHT: f64 = 16.0;
const GRID_LINES: u32 = 5;
const VERTICAL_CURVE_COLOR: (f64, f64, f64) = (0.9, 0.38, 0.0);
/// How long the dot stays after the mouse stops.
const DOT_LINGER: Duration = Duration::from_millis(1200);
const SIDE_BY_SIDE_HEIGHT: i32 = 220;
/// Height over width of the plot when it sits above the controls.
const STACKED_ASPECT: f64 = 0.8;

pub struct Graph {
    root: gtk::Box,
    area: gtk::DrawingArea,
    profile: Rc<RefCell<Profile>>,
    view: Cell<View>,
    speed_range: Cell<f64>,
    live: Cell<Option<(f64, Instant)>>,
    fading: Cell<bool>,
    stacked: Cell<bool>,
}

struct Plot {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    max_x: f64,
    max_y: f64,
}

impl Plot {
    fn point(&self, x: f64, y: f64) -> (f64, f64) {
        (self.left + x / self.max_x * self.width, self.top + self.height - y / self.max_y * self.height)
    }
}

fn nice_ceiling(value: f64) -> f64 {
    if value <= 0.0 || !value.is_finite() {
        return 1.0;
    }
    let magnitude = 10f64.powf(value.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|step| step * magnitude).find(|c| *c >= value).unwrap_or(value)
}

fn format_tick(value: f64) -> String {
    if value >= 10.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn rgb(color: &gtk::gdk::RGBA) -> (f64, f64, f64) {
    (f64::from(color.red()), f64::from(color.green()), f64::from(color.blue()))
}

impl Graph {
    pub fn new(profile: Rc<RefCell<Profile>>) -> Rc<Self> {
        // The area carries the accent style class so its color is the
        // accent color; the grid takes the plain text color from its parent.
        let area = gtk::DrawingArea::builder().content_height(220).hexpand(true).vexpand(true).build();
        area.add_css_class("accent");
        // The view switcher sits inside the graph's card, above the plot it
        // controls.
        let switcher =
            gtk::Box::builder().halign(gtk::Align::Center).margin_top(10).css_classes(["linked"]).build();
        let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["card"]).build();
        card.append(&switcher);
        card.append(&area);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        root.append(&card);

        let graph = Rc::new(Self {
            root,
            area,
            profile,
            view: Cell::new(View::Sensitivity),
            speed_range: Cell::new(DEFAULT_SPEED_RANGE),
            live: Cell::new(None),
            fading: Cell::new(false),
            stacked: Cell::new(false),
        });

        let mut first: Option<gtk::ToggleButton> = None;
        for view in View::ALL {
            let button = gtk::ToggleButton::builder().label(view.label()).tooltip_text(view.tooltip()).css_classes(["small"]).build();
            button.set_active(view == View::Sensitivity);
            if let Some(first) = &first {
                button.set_group(Some(first));
            } else {
                first = Some(button.clone());
            }
            let weak = Rc::downgrade(&graph);
            button.connect_toggled(move |button| {
                if let (true, Some(graph)) = (button.is_active(), weak.upgrade()) {
                    graph.view.set(view);
                    graph.redraw();
                }
            });
            switcher.append(&button);
        }

        // Stacked, the plot's height follows its width so it stays close to
        // square instead of getting squeezed.
        let weak = Rc::downgrade(&graph);
        graph.area.connect_resize(move |area, width, _| {
            let Some(graph) = weak.upgrade() else { return };
            let wanted = if graph.stacked.get() {
                (f64::from(width) * STACKED_ASPECT) as i32
            } else {
                SIDE_BY_SIDE_HEIGHT
            };
            if area.content_height() != wanted {
                let area = area.clone();
                glib::idle_add_local_once(move || area.set_content_height(wanted));
            }
        });
        let weak = Rc::downgrade(&graph);
        graph.area.set_draw_func(move |area, cr, width, height| {
            if let Some(graph) = weak.upgrade() {
                graph.draw(area, cr, f64::from(width), f64::from(height));
            }
        });
        graph
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Whether the graph sits above the controls rather than beside them.
    pub fn set_stacked(&self, stacked: bool) {
        self.stacked.set(stacked);
        self.area.set_vexpand(!stacked);
        if !stacked {
            self.area.set_content_height(SIDE_BY_SIDE_HEIGHT);
        }
        self.area.queue_resize();
    }

    pub fn redraw(&self) {
        self.area.queue_draw();
    }

    pub fn show_live_speed(self: &Rc<Self>, speed: f64) {
        if speed * 1.15 > self.speed_range.get() {
            self.speed_range.set(nice_ceiling(speed * 1.15));
        }
        self.live.set(Some((speed, Instant::now())));
        self.redraw();
        if !self.fading.replace(true) {
            self.fade_later();
        }
    }

    /// Hides the dot once the mouse has been still for a moment.
    fn fade_later(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(DOT_LINGER, move || {
            let Some(graph) = weak.upgrade() else { return };
            match graph.live.get() {
                Some((_, at)) if at.elapsed() < DOT_LINGER => graph.fade_later(),
                _ => {
                    graph.live.set(None);
                    graph.fading.set(false);
                    graph.redraw();
                }
            }
        });
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &Context, width: f64, height: f64) {
        let profile = self.profile.borrow();
        let view = self.view.get();
        let max_x = self.speed_range.get();
        let speeds: Vec<f64> = (0..=SAMPLES).map(|i| max_x * f64::from(i) / f64::from(SAMPLES)).collect();
        let curves: Vec<(Axis, Vec<CurvePoint>)> = profile
            .curve_axes()
            .iter()
            .map(|&axis| (axis, sample_curve(&profile, axis, speeds.iter().copied())))
            .collect();
        let highest = curves
            .iter()
            .flat_map(|(_, points)| points.iter().map(|point| view.value(point)))
            .filter(|value| value.is_finite())
            .fold(0.0f64, f64::max);
        let floor = if view == View::Velocity { 1.0 } else { 1.5 };
        let plot = Plot {
            left: MARGIN_LEFT,
            top: MARGIN_TOP,
            width: (width - MARGIN_LEFT - MARGIN_RIGHT).max(1.0),
            height: (height - MARGIN_TOP - MARGIN_BOTTOM).max(1.0),
            max_x,
            max_y: nice_ceiling((highest * 1.1).max(floor)),
        };
        let foreground = area.parent().map_or_else(|| area.color(), |parent| parent.color());
        let accent = rgb(&area.color());
        self.draw_grid(cr, &plot, &foreground);
        for (axis, points) in &curves {
            let (r, g, b) = if *axis == Axis::X { accent } else { VERTICAL_CURVE_COLOR };
            cr.set_source_rgb(r, g, b);
            cr.set_line_width(2.5);
            for (i, point) in points.iter().enumerate() {
                let (x, y) = plot.point(point.input_speed, view.value(point).clamp(0.0, plot.max_y));
                if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
            }
            let _ = cr.stroke();
        }
        if let Some((speed, _)) = self.live.get() {
            let speed = speed.min(max_x);
            if let Some(point) = sample_curve(&profile, Axis::X, [speed]).first() {
                let (x, y) = plot.point(speed, view.value(point).clamp(0.0, plot.max_y));
                cr.set_source_rgba(accent.0, accent.1, accent.2, 0.25);
                cr.arc(x, y, 10.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                cr.set_source_rgb(accent.0, accent.1, accent.2);
                cr.arc(x, y, 5.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
        }
    }

    fn draw_grid(&self, cr: &Context, plot: &Plot, foreground: &gtk::gdk::RGBA) {
        let (r, g, b) = rgb(foreground);
        cr.set_line_width(1.0);
        cr.set_font_size(11.0);
        for i in 0..=GRID_LINES {
            let fraction = f64::from(i) / f64::from(GRID_LINES);
            let (x, _) = plot.point(plot.max_x * fraction, 0.0);
            let (_, y) = plot.point(0.0, plot.max_y * fraction);
            cr.set_source_rgba(r, g, b, 0.1);
            cr.move_to(x.round() + 0.5, plot.top);
            cr.line_to(x.round() + 0.5, plot.top + plot.height);
            cr.move_to(plot.left, y.round() + 0.5);
            cr.line_to(plot.left + plot.width, y.round() + 0.5);
            let _ = cr.stroke();
            cr.set_source_rgba(r, g, b, 0.55);
            let x_label = format_tick(plot.max_x * fraction);
            if let Ok(extents) = cr.text_extents(&x_label) {
                cr.move_to(x - extents.width() / 2.0, plot.top + plot.height + 16.0);
                let _ = cr.show_text(&x_label);
            }
            let y_label = format_tick(plot.max_y * fraction);
            if let Ok(extents) = cr.text_extents(&y_label) {
                cr.move_to(plot.left - extents.width() - 8.0, y + extents.height() / 2.0);
                let _ = cr.show_text(&y_label);
            }
        }
        cr.set_source_rgba(r, g, b, 0.7);
        let caption = "Input Speed (counts/ms)";
        if let Ok(extents) = cr.text_extents(caption) {
            cr.move_to(plot.left + (plot.width - extents.width()) / 2.0, plot.top + plot.height + 36.0);
            let _ = cr.show_text(caption);
        }
    }
}
