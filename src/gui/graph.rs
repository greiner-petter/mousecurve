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

const SAMPLES: u32 = 320;
const DEFAULT_SPEED_RANGE: f64 = 40.0;
const MARGIN_LEFT: f64 = 48.0;
const MARGIN_BOTTOM: f64 = 44.0;
const MARGIN_TOP: f64 = 12.0;
const MARGIN_RIGHT: f64 = 16.0;
const VERTICAL_CURVE_COLOR: (f64, f64, f64) = (0.9, 0.38, 0.0);
const SIDE_BY_SIDE_HEIGHT: i32 = 220;
/// Height over width of the plot when it sits above the controls.
const STACKED_ASPECT: f64 = 0.8;
/// How quickly the dot catches up with the mouse. Samples arrive about every
/// 16 ms and each one is a single noisy report, so the dot glides toward
/// them rather than jumping.
const DOT_FOLLOW: Duration = Duration::from_millis(30);
/// How long the dot stays after the mouse stops, then how long it fades.
const DOT_LINGER: Duration = Duration::from_millis(700);
const DOT_FADE: Duration = Duration::from_millis(400);
const ZOOM_STEP: f64 = 1.15;
const MIN_SPAN: f64 = 0.01;

/// The part of the plane the plot shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Viewport {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

impl Viewport {
    /// Scales the viewport by `factor` around the point (`x`, `y`).
    fn zoomed(self, factor: f64, x: f64, y: f64) -> Self {
        let scale = |low: f64, high: f64, at: f64| {
            let span = ((high - low) * factor).max(MIN_SPAN);
            let low = (at - (at - low) * span / (high - low)).max(0.0);
            (low, low + span)
        };
        let (x0, x1) = scale(self.x0, self.x1, x);
        let (y0, y1) = scale(self.y0, self.y1, y);
        Self { x0, x1, y0, y1 }
    }

    /// Moves the viewport, never past zero on either axis.
    fn panned(self, dx: f64, dy: f64) -> Self {
        let dx = dx.max(-self.x0);
        let dy = dy.max(-self.y0);
        Self { x0: self.x0 + dx, x1: self.x1 + dx, y0: self.y0 + dy, y1: self.y1 + dy }
    }
}

struct LiveDot {
    target: f64,
    shown: f64,
    last_sample: Instant,
    last_frame: Option<i64>,
}

pub struct Graph {
    root: gtk::Box,
    area: gtk::DrawingArea,
    reset_zoom: gtk::Button,
    profile: Rc<RefCell<Profile>>,
    view: Cell<View>,
    speed_range: Cell<f64>,
    /// Set once the user zooms or pans; until then the plot fits itself.
    manual: Cell<Option<Viewport>>,
    drag_start: Cell<Option<Viewport>>,
    pointer: Cell<(f64, f64)>,
    dot: RefCell<Option<LiveDot>>,
    ticking: Cell<bool>,
    stacked: Cell<bool>,
}

struct Plot {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    viewport: Viewport,
}

impl Plot {
    fn new(width: f64, height: f64, viewport: Viewport) -> Self {
        Self {
            left: MARGIN_LEFT,
            top: MARGIN_TOP,
            width: (width - MARGIN_LEFT - MARGIN_RIGHT).max(1.0),
            height: (height - MARGIN_TOP - MARGIN_BOTTOM).max(1.0),
            viewport,
        }
    }

    fn point(&self, x: f64, y: f64) -> (f64, f64) {
        let v = self.viewport;
        (
            self.left + (x - v.x0) / (v.x1 - v.x0) * self.width,
            self.top + self.height - (y - v.y0) / (v.y1 - v.y0) * self.height,
        )
    }

    fn value_at(&self, px: f64, py: f64) -> (f64, f64) {
        let v = self.viewport;
        (
            v.x0 + (px - self.left) / self.width * (v.x1 - v.x0),
            v.y0 + (self.top + self.height - py) / self.height * (v.y1 - v.y0),
        )
    }

    /// Data units per pixel on each axis.
    fn units_per_pixel(&self) -> (f64, f64) {
        let v = self.viewport;
        ((v.x1 - v.x0) / self.width, (v.y1 - v.y0) / self.height)
    }
}

fn nice_ceiling(value: f64) -> f64 {
    if value <= 0.0 || !value.is_finite() {
        return 1.0;
    }
    let magnitude = 10f64.powf(value.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|step| step * magnitude).find(|c| *c >= value).unwrap_or(value)
}

/// A round step that splits `span` into about five parts.
fn tick_step(span: f64) -> f64 {
    nice_ceiling(span / 5.0)
}

fn ticks(low: f64, high: f64) -> impl Iterator<Item = f64> {
    let step = tick_step(high - low);
    let first = (low / step).ceil() as i64;
    let last = (high / step + 1e-9).floor() as i64;
    (first..=last).map(move |i| i as f64 * step)
}

fn format_tick(value: f64, step: f64) -> String {
    let digits = if step >= 1.0 { 0 } else { (-step.log10()).ceil() as usize };
    format!("{value:.digits$}")
}

fn rgb(color: &gtk::gdk::RGBA) -> (f64, f64, f64) {
    (f64::from(color.red()), f64::from(color.green()), f64::from(color.blue()))
}

impl Graph {
    pub fn new(profile: Rc<RefCell<Profile>>) -> Rc<Self> {
        // The area carries the accent style class so its color is the
        // accent color; the grid takes the plain text color from its parent.
        let area = gtk::DrawingArea::builder().content_height(SIDE_BY_SIDE_HEIGHT).hexpand(true).vexpand(true).build();
        area.add_css_class("accent");
        area.set_tooltip_text(Some("Scroll to zoom, drag to move, double-click to fit"));
        let switcher = gtk::Box::builder().css_classes(["linked"]).build();
        switcher.set_halign(gtk::Align::Center);
        switcher.set_margin_top(10);
        let reset_zoom = gtk::Button::builder()
            .label("Reset Zoom")
            .tooltip_text("Fit the graph to the curve again")
            .css_classes(["osd", "small"])
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_top(6)
            .margin_end(6)
            .visible(false)
            .build();
        // The view switcher sits inside the graph's card, above the plot it
        // controls; the zoom reset floats in the plot's corner while zoomed.
        let plot = gtk::Overlay::builder().child(&area).build();
        plot.add_overlay(&reset_zoom);
        let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["card"]).build();
        card.append(&switcher);
        card.append(&plot);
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
            reset_zoom,
            profile,
            view: Cell::new(View::Sensitivity),
            speed_range: Cell::new(DEFAULT_SPEED_RANGE),
            manual: Cell::new(None),
            drag_start: Cell::new(None),
            pointer: Cell::new((0.0, 0.0)),
            dot: RefCell::new(None),
            ticking: Cell::new(false),
            stacked: Cell::new(false),
        });

        let mut first: Option<gtk::ToggleButton> = None;
        for view in View::ALL {
            let button = gtk::ToggleButton::builder()
                .label(view.label())
                .tooltip_text(view.tooltip())
                .css_classes(["small"])
                .build();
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
                    graph.fit();
                }
            });
            switcher.append(&button);
        }
        let weak = Rc::downgrade(&graph);
        graph.reset_zoom.connect_clicked(move |_| {
            if let Some(graph) = weak.upgrade() {
                graph.fit();
            }
        });
        graph.connect_navigation();

        // Stacked, the plot's height follows its width so it stays close to
        // square instead of getting squeezed.
        let weak = Rc::downgrade(&graph);
        graph.area.connect_resize(move |area, width, _| {
            let Some(graph) = weak.upgrade() else { return };
            let wanted =
                if graph.stacked.get() { (f64::from(width) * STACKED_ASPECT) as i32 } else { SIDE_BY_SIDE_HEIGHT };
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

    /// Scroll to zoom around the pointer, drag to pan, double-click to fit.
    fn connect_navigation(self: &Rc<Self>) {
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_motion(move |_, x, y| {
            if let Some(graph) = weak.upgrade() {
                graph.pointer.set((x, y));
            }
        });
        self.area.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::KINETIC,
        );
        let weak = Rc::downgrade(self);
        scroll.connect_scroll(move |_, _, dy| {
            let Some(graph) = weak.upgrade() else { return glib::Propagation::Proceed };
            let plot = graph.plot();
            let (px, py) = graph.pointer.get();
            let (x, y) = plot.value_at(px, py);
            graph.set_manual(plot.viewport.zoomed(ZOOM_STEP.powf(dy), x, y));
            glib::Propagation::Stop
        });
        self.area.add_controller(scroll);

        let drag = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(move |_, _, _| {
            if let Some(graph) = weak.upgrade() {
                graph.drag_start.set(Some(graph.plot().viewport));
                graph.area.set_cursor_from_name(Some("grabbing"));
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_update(move |_, dx, dy| {
            let Some(graph) = weak.upgrade() else { return };
            let Some(start) = graph.drag_start.get() else { return };
            if dx.abs() < 2.0 && dy.abs() < 2.0 && graph.manual.get().is_none() {
                return;
            }
            let (ux, uy) =
                Plot::new(f64::from(graph.area.width()), f64::from(graph.area.height()), start).units_per_pixel();
            graph.set_manual(start.panned(-dx * ux, dy * uy));
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_end(move |_, _, _| {
            if let Some(graph) = weak.upgrade() {
                graph.drag_start.set(None);
                graph.area.set_cursor_from_name(None);
            }
        });
        self.area.add_controller(drag);

        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |_, presses, _, _| {
            if let (2, Some(graph)) = (presses, weak.upgrade()) {
                graph.fit();
            }
        });
        self.area.add_controller(click);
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

    fn set_manual(&self, viewport: Viewport) {
        self.manual.set(Some(viewport));
        self.reset_zoom.set_visible(true);
        self.redraw();
    }

    /// Goes back to fitting the plot to the curve.
    fn fit(&self) {
        self.manual.set(None);
        self.speed_range.set(DEFAULT_SPEED_RANGE);
        self.reset_zoom.set_visible(false);
        self.redraw();
    }

    fn plot(&self) -> Plot {
        Plot::new(f64::from(self.area.width()), f64::from(self.area.height()), self.viewport())
    }

    /// What the plot shows: the user's zoom, or the curve from zero to a
    /// little past the fastest recent speed.
    fn viewport(&self) -> Viewport {
        if let Some(manual) = self.manual.get() {
            return manual;
        }
        let max_x = self.speed_range.get();
        let profile = self.profile.borrow();
        let view = self.view.get();
        let speeds = (0..=SAMPLES / 4).map(|i| max_x * f64::from(i) / f64::from(SAMPLES / 4));
        let highest = profile
            .curve_axes()
            .iter()
            .flat_map(|&axis| sample_curve(&profile, axis, speeds.clone()))
            .map(|point| view.value(&point))
            .filter(|value| value.is_finite())
            .fold(0.0f64, f64::max);
        let floor = if view == View::Velocity { 1.0 } else { 1.5 };
        Viewport { x0: 0.0, x1: max_x, y0: 0.0, y1: nice_ceiling((highest * 1.1).max(floor)) }
    }

    pub fn show_live_speed(self: &Rc<Self>, speed: f64) {
        if self.manual.get().is_none() && speed * 1.15 > self.speed_range.get() {
            self.speed_range.set(nice_ceiling(speed * 1.15));
        }
        let now = Instant::now();
        let mut dot = self.dot.borrow_mut();
        match dot.as_mut() {
            Some(dot) => {
                dot.target = speed;
                dot.last_sample = now;
            }
            None => *dot = Some(LiveDot { target: speed, shown: speed, last_sample: now, last_frame: None }),
        }
        drop(dot);
        if !self.ticking.replace(true) {
            self.animate();
        }
    }

    /// Moves the dot a little closer to the latest speed on every frame the
    /// display draws, and fades it out once the mouse rests.
    fn animate(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.area.add_tick_callback(move |area, clock| {
            let Some(graph) = weak.upgrade() else { return glib::ControlFlow::Break };
            let mut slot = graph.dot.borrow_mut();
            let Some(dot) = slot.as_mut() else {
                graph.ticking.set(false);
                return glib::ControlFlow::Break;
            };
            let frame = clock.frame_time();
            let elapsed = dot.last_frame.map_or(0.0, |last| (frame - last) as f64 / 1e6);
            dot.last_frame = Some(frame);
            let follow = 1.0 - (-elapsed / DOT_FOLLOW.as_secs_f64()).exp();
            dot.shown += (dot.target - dot.shown) * follow;
            if dot.last_sample.elapsed() > DOT_LINGER + DOT_FADE {
                *slot = None;
                graph.ticking.set(false);
                area.queue_draw();
                return glib::ControlFlow::Break;
            }
            area.queue_draw();
            glib::ControlFlow::Continue
        });
    }

    fn dot_opacity(dot: &LiveDot) -> f64 {
        let idle = dot.last_sample.elapsed();
        if idle <= DOT_LINGER {
            1.0
        } else {
            1.0 - ((idle - DOT_LINGER).as_secs_f64() / DOT_FADE.as_secs_f64()).min(1.0)
        }
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &Context, width: f64, height: f64) {
        let viewport = self.viewport();
        let plot = Plot::new(width, height, viewport);
        let profile = self.profile.borrow();
        let view = self.view.get();
        let foreground = area.parent().map_or_else(|| area.color(), |parent| parent.color());
        let accent = rgb(&area.color());
        self.draw_grid(cr, &plot, &foreground);

        cr.save().ok();
        cr.rectangle(plot.left, plot.top, plot.width, plot.height);
        cr.clip();
        let speeds: Vec<f64> = (0..=SAMPLES)
            .map(|i| viewport.x0 + (viewport.x1 - viewport.x0) * f64::from(i) / f64::from(SAMPLES))
            .collect();
        for &axis in profile.curve_axes() {
            let points: Vec<CurvePoint> = sample_curve(&profile, axis, speeds.iter().copied());
            let (r, g, b) = if axis == Axis::X { accent } else { VERTICAL_CURVE_COLOR };
            cr.set_source_rgb(r, g, b);
            cr.set_line_width(2.5);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            let mut started = false;
            for point in &points {
                let value = view.value(point);
                if !value.is_finite() {
                    started = false;
                    continue;
                }
                let (x, y) = plot.point(point.input_speed, value);
                if started {
                    cr.line_to(x, y)
                } else {
                    cr.move_to(x, y)
                }
                started = true;
            }
            let _ = cr.stroke();
        }
        if let Some(dot) = self.dot.borrow().as_ref()
            && let Some(point) = sample_curve(&profile, Axis::X, [dot.shown]).first()
        {
            let opacity = Self::dot_opacity(dot);
            let (x, y) = plot.point(dot.shown, view.value(point));
            cr.set_source_rgba(accent.0, accent.1, accent.2, 0.25 * opacity);
            cr.arc(x, y, 10.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            cr.set_source_rgba(accent.0, accent.1, accent.2, opacity);
            cr.arc(x, y, 5.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        cr.restore().ok();
    }

    fn draw_grid(&self, cr: &Context, plot: &Plot, foreground: &gtk::gdk::RGBA) {
        let (r, g, b) = rgb(foreground);
        let v = plot.viewport;
        cr.set_line_width(1.0);
        cr.set_font_size(11.0);
        let x_step = tick_step(v.x1 - v.x0);
        for value in ticks(v.x0, v.x1) {
            let (x, _) = plot.point(value, v.y0);
            cr.set_source_rgba(r, g, b, 0.1);
            cr.move_to(x.round() + 0.5, plot.top);
            cr.line_to(x.round() + 0.5, plot.top + plot.height);
            let _ = cr.stroke();
            cr.set_source_rgba(r, g, b, 0.55);
            let label = format_tick(value, x_step);
            if let Ok(extents) = cr.text_extents(&label) {
                cr.move_to(x - extents.width() / 2.0, plot.top + plot.height + 16.0);
                let _ = cr.show_text(&label);
            }
        }
        let y_step = tick_step(v.y1 - v.y0);
        for value in ticks(v.y0, v.y1) {
            let (_, y) = plot.point(v.x0, value);
            cr.set_source_rgba(r, g, b, 0.1);
            cr.move_to(plot.left, y.round() + 0.5);
            cr.line_to(plot.left + plot.width, y.round() + 0.5);
            let _ = cr.stroke();
            cr.set_source_rgba(r, g, b, 0.55);
            let label = format_tick(value, y_step);
            if let Ok(extents) = cr.text_extents(&label) {
                cr.move_to(plot.left - extents.width() - 8.0, y + extents.height() / 2.0);
                let _ = cr.show_text(&label);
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
