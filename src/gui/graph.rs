//! The curve, with a dot that follows the mouse while it moves.

use crate::accel::{Axis, CurvePoint, Profile, sample_curve};
use crate::config::Config;
use gtk::cairo::Context;
use gtk::glib;
use gtk::prelude::*;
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
    /// Each view with its name and what it shows.
    const ALL: [(View, &str, &str); 3] = [
        (View::Sensitivity, "Sensitivity", "How much each movement is multiplied"),
        (View::Velocity, "Output Speed", "How fast the pointer moves for a given hand speed"),
        (View::Gain, "Gain", "How much the pointer speeds up when your hand speeds up"),
    ];

    fn label(self) -> &'static str {
        View::ALL.iter().find(|(view, ..)| *view == self).map_or("", |(_, label, _)| label)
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
const MARGIN_LEFT: f64 = 40.0;
const MARGIN_BOTTOM: f64 = 44.0;
const MARGIN_TOP: f64 = 8.0;
const MARGIN_RIGHT: f64 = 18.0;
/// With separate curves, neither is the accent color, which also marks the
/// selected controls: horizontal is teal and vertical orange, a pair that
/// stays apart for colorblind eyes too.
const HORIZONTAL_COLOR: (f64, f64, f64) = (0.0, 0.659, 0.533);
const VERTICAL_COLOR: (f64, f64, f64) = (0.906, 0.4, 0.141);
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
    value: gtk::Label,
    detail: gtk::Label,
    /// The input speed under the pointer while dragging.
    reading: Cell<Option<f64>>,
    config: Rc<RefCell<Config>>,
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

/// A curve's color: the accent when it is the only one.
fn curve_color(axis: Axis, separate: bool, accent: (f64, f64, f64)) -> (f64, f64, f64) {
    match (separate, axis) {
        (false, _) => accent,
        (true, Axis::X) => HORIZONTAL_COLOR,
        (true, Axis::Y) => VERTICAL_COLOR,
    }
}

impl Graph {
    /// The curve, out of the shared settings.
    fn profile(&self) -> std::cell::Ref<'_, Profile> {
        std::cell::Ref::map(self.config.borrow(), |config| &config.curve)
    }

    pub fn new(config: Rc<RefCell<Config>>) -> Rc<Self> {
        // The area carries the accent style class so its color is the
        // accent color; the grid takes the plain text color from its parent.
        let area = gtk::DrawingArea::builder().content_height(SIDE_BY_SIDE_HEIGHT).hexpand(true).vexpand(true).build();
        area.add_css_class("accent");
        let switcher = gtk::Box::builder().css_classes(["segmented"]).valign(gtk::Align::Center).build();
        let reset_zoom = gtk::Button::builder()
            .label("Fit")
            .tooltip_text("Fit the graph to the curve again")
            .css_classes(["flat"])
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        // Beside the view switcher: the view's name, or the curves' values
        // where the mouse is or the pointer reads. Below: how to use the
        // graph, or the speed the values are at.
        let value = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["title-4", "numeric"])
            .build();
        let detail = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(4)
            .css_classes(["caption", "dim-label", "numeric"])
            .build();
        // The same insets as the rows beside it: 10px from the top, 12px
        // from the sides.
        let header = gtk::Box::builder().spacing(10).margin_top(10).margin_start(12).margin_end(12).build();
        let controls = gtk::Box::builder().spacing(6).valign(gtk::Align::Center).build();
        controls.append(&reset_zoom);
        controls.append(&switcher);
        header.append(&value);
        header.append(&controls);
        let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["card"]).build();
        card.append(&header);
        card.append(&detail);
        card.append(&area);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(6)
            .build();
        root.append(&card);

        let graph = Rc::new(Self {
            root,
            area,
            reset_zoom,
            value,
            detail,
            reading: Cell::new(None),
            config,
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
        for (view, label, tooltip) in View::ALL {
            let button = gtk::ToggleButton::builder().label(label).tooltip_text(tooltip).build();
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
                    graph.update_readout();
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
        graph.update_readout();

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

    /// Scroll to zoom around the pointer, drag to read, right-drag to pan, double-click to fit.
    fn connect_navigation(self: &Rc<Self>) {
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_motion(move |_, x, y| {
            if let Some(graph) = weak.upgrade() {
                graph.pointer.set((x, y));
            }
        });
        self.area.add_controller(motion);

        // Dragging reads the curves under the pointer.
        let read = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        read.connect_drag_begin(move |_, x, _| {
            if let Some(graph) = weak.upgrade() {
                graph.read_at(Some(x));
            }
        });
        let weak = Rc::downgrade(self);
        read.connect_drag_update(move |gesture, dx, _| {
            if let (Some(graph), Some((x, _))) = (weak.upgrade(), gesture.start_point()) {
                graph.read_at(Some(x + dx));
            }
        });
        let weak = Rc::downgrade(self);
        read.connect_drag_end(move |_, _, _| {
            if let Some(graph) = weak.upgrade() {
                graph.read_at(None);
            }
        });
        self.area.add_controller(read);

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

        // Right-dragging pans.
        let drag = gtk::GestureDrag::builder().button(gtk::gdk::BUTTON_SECONDARY).build();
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
        // Stacked, it sits in the controls' column, which has the margins.
        let margin = if stacked { 0 } else { 12 };
        self.root.set_margin_top(margin);
        self.root.set_margin_bottom(margin);
        self.root.set_margin_start(margin);
        self.root.set_margin_end(if stacked { 0 } else { 6 });
        self.area.set_vexpand(!stacked);
        if !stacked {
            self.area.set_content_height(SIDE_BY_SIDE_HEIGHT);
        }
        self.area.queue_resize();
    }

    pub fn redraw(&self) {
        self.area.queue_draw();
        self.update_readout();
    }

    /// Reads the curves at the pointer's x position, or stops with `None`.
    fn read_at(&self, x: Option<f64>) {
        let plot = self.plot();
        let speed = x.map(|x| plot.value_at(x.clamp(plot.left, plot.left + plot.width), plot.top).0);
        self.reading.set(speed);
        self.redraw();
    }

    /// The speed the readout and the markers describe: the pointer's while
    /// dragging, else the mouse's while it moves, with whether it is the
    /// mouse's.
    fn probe(&self) -> Option<(bool, f64)> {
        if let Some(speed) = self.reading.get() {
            return Some((false, speed));
        }
        self.dot.borrow().as_ref().map(|dot| (true, dot.shown))
    }

    fn update_readout(&self) {
        let view = self.view.get();
        let Some((live, speed)) = self.probe() else {
            self.value.set_label(view.label());
            self.detail.set_label("Drag to read values · right-drag to move · scroll to zoom");
            return;
        };
        let profile = self.profile();
        let format = |value: f64| match view {
            View::Sensitivity => format!("{value:.2}×"),
            View::Velocity => format!("{value:.1} counts/ms"),
            View::Gain => format!("{value:.2}"),
        };
        // One value per curve. Split, each gets a dot in its curve's color;
        // the numbers stay in the text color so they read well.
        let axes = profile.curve_axes();
        let values: Vec<String> = axes
            .iter()
            .filter_map(|&axis| {
                let point = sample_curve(&profile, axis, [speed]).into_iter().next()?;
                let text = glib::markup_escape_text(&format(view.value(&point)));
                Some(if axes.len() == 1 {
                    text.to_string()
                } else {
                    let (r, g, b) = curve_color(axis, true, (0.0, 0.0, 0.0));
                    let hex = |c: f64| (c * 255.0).round() as u8;
                    format!(
                        "<span foreground=\"#{:02x}{:02x}{:02x}\" size=\"80%\" rise=\"1pt\">●</span> {text}",
                        hex(r),
                        hex(g),
                        hex(b)
                    )
                })
            })
            .collect();
        self.value.set_markup(&values.join("    "));
        let at = if live { "Your mouse at" } else { "At" };
        self.detail.set_label(&format!("{at} {speed:.1} counts/ms"));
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
        let profile = self.profile();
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
        self.area.add_tick_callback(move |_, clock| {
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
                drop(slot);
                graph.ticking.set(false);
                graph.redraw();
                return glib::ControlFlow::Break;
            }
            drop(slot);
            graph.redraw();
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
        let profile = self.profile();
        let view = self.view.get();
        let foreground = rgb(&area.parent().map_or_else(|| area.color(), |parent| parent.color()));
        let accent = rgb(&area.color());
        let separate = profile.curve_axes().len() > 1;
        // The card is a light tint over the window: near this gray in the
        // dark style and white in the light one.
        let surface = if adw::StyleManager::default().is_dark() { (0.21, 0.21, 0.21) } else { (1.0, 1.0, 1.0) };
        self.draw_grid(area, cr, &plot, foreground);

        cr.save().ok();
        cr.rectangle(plot.left, plot.top, plot.width, plot.height);
        cr.clip();
        // 1× is where the curve neither speeds up nor slows down the pointer.
        if view != View::Velocity && viewport.y0 < 1.0 && viewport.y1 > 1.0 {
            let (_, y) = plot.point(0.0, 1.0);
            cr.set_source_rgba(foreground.0, foreground.1, foreground.2, 0.35);
            cr.set_dash(&[4.0, 4.0], 0.0);
            cr.move_to(plot.left, y.round() + 0.5);
            cr.line_to(plot.left + plot.width, y.round() + 0.5);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
        }
        let speeds: Vec<f64> = (0..=SAMPLES)
            .map(|i| viewport.x0 + (viewport.x1 - viewport.x0) * f64::from(i) / f64::from(SAMPLES))
            .collect();
        // The vertical curve first, so the main one stays on top.
        for &axis in profile.curve_axes().iter().rev() {
            let points: Vec<(f64, f64)> = sample_curve(&profile, axis, speeds.iter().copied())
                .iter()
                .map(|point| (point.input_speed, view.value(point)))
                .filter(|(_, value)| value.is_finite())
                .map(|(speed, value)| plot.point(speed, value))
                .collect();
            let Some(&(first_x, _)) = points.first() else { continue };
            let (r, g, b) = curve_color(axis, separate, accent);
            let trace = |cr: &Context| {
                for (index, &(x, y)) in points.iter().enumerate() {
                    if index == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
                }
            };
            {
                // A soft fill under the curve, fading toward the bottom.
                trace(cr);
                let bottom = plot.top + plot.height;
                cr.line_to(points[points.len() - 1].0, bottom);
                cr.line_to(first_x, bottom);
                cr.close_path();
                let fill = gtk::cairo::LinearGradient::new(0.0, plot.top, 0.0, bottom);
                fill.add_color_stop_rgba(0.0, r, g, b, if separate { 0.12 } else { 0.16 });
                fill.add_color_stop_rgba(1.0, r, g, b, 0.0);
                let _ = cr.set_source(&fill);
                let _ = cr.fill();
            }
            trace(cr);
            cr.set_source_rgb(r, g, b);
            cr.set_line_width(2.5);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            let _ = cr.stroke();
        }
        if let Some((live, speed)) = self.probe() {
            let opacity = if live { self.dot.borrow().as_ref().map_or(1.0, Self::dot_opacity) } else { 1.0 };
            let points: Vec<(Axis, f64)> = profile
                .curve_axes()
                .iter()
                .filter_map(|&axis| Some((axis, view.value(sample_curve(&profile, axis, [speed]).first()?))))
                .filter(|(_, value)| value.is_finite())
                .collect();
            // A guide from the axis up to the highest point being read.
            if let Some(top) = points.iter().map(|(_, value)| *value).reduce(f64::max) {
                let (x, y) = plot.point(speed, top);
                cr.set_source_rgba(foreground.0, foreground.1, foreground.2, 0.4 * opacity);
                cr.set_line_width(1.0);
                cr.set_dash(&[3.0, 3.0], 0.0);
                cr.move_to(x.round() + 0.5, plot.top + plot.height);
                cr.line_to(x.round() + 0.5, y);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }
            for (axis, value) in points {
                let (r, g, b) = curve_color(axis, separate, accent);
                let (x, y) = plot.point(speed, value);
                // A ring in the card's color sets the dot off from the line.
                let (sr, sg, sb) = surface;
                cr.set_source_rgba(sr, sg, sb, opacity);
                cr.arc(x, y, 7.5, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                cr.set_source_rgba(r, g, b, opacity);
                cr.arc(x, y, 5.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
        }
        cr.restore().ok();
    }

    /// Writes `text` in the widget's own font, at a smaller size.
    fn label(area: &gtk::DrawingArea, text: &str) -> gtk::pango::Layout {
        let layout = area.create_pango_layout(Some(text));
        let attributes = gtk::pango::AttrList::new();
        attributes.insert(gtk::pango::AttrFloat::new_scale(0.82));
        attributes.insert(gtk::pango::AttrFontFeatures::new("tnum"));
        layout.set_attributes(Some(&attributes));
        layout
    }

    fn draw_grid(&self, area: &gtk::DrawingArea, cr: &Context, plot: &Plot, (r, g, b): (f64, f64, f64)) {
        let v = plot.viewport;
        let bottom = plot.top + plot.height;
        cr.set_line_width(1.0);
        let x_step = tick_step(v.x1 - v.x0);
        for value in ticks(v.x0, v.x1) {
            let (x, _) = plot.point(value, v.y0);
            cr.set_source_rgba(r, g, b, 0.06);
            cr.move_to(x.round() + 0.5, plot.top);
            cr.line_to(x.round() + 0.5, bottom);
            let _ = cr.stroke();
            let layout = Self::label(area, &format_tick(value, x_step));
            let (width, _) = layout.pixel_size();
            cr.set_source_rgba(r, g, b, 0.55);
            cr.move_to(x - f64::from(width) / 2.0, bottom + 6.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
        let y_step = tick_step(v.y1 - v.y0);
        for value in ticks(v.y0, v.y1) {
            let (_, y) = plot.point(v.x0, value);
            cr.set_source_rgba(r, g, b, if value == 0.0 { 0.2 } else { 0.08 });
            cr.move_to(plot.left, y.round() + 0.5);
            cr.line_to(plot.left + plot.width, y.round() + 0.5);
            let _ = cr.stroke();
            let layout = Self::label(area, &format_tick(value, y_step));
            let (width, height) = layout.pixel_size();
            cr.set_source_rgba(r, g, b, 0.55);
            cr.move_to(plot.left - f64::from(width) - 8.0, y - f64::from(height) / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
        let caption = Self::label(area, "Input speed (counts/ms)");
        let (width, _) = caption.pixel_size();
        cr.set_source_rgba(r, g, b, 0.55);
        cr.move_to(plot.left + (plot.width - f64::from(width)) / 2.0, bottom + 22.0);
        pangocairo::functions::show_layout(cr, &caption);
        if self.profile().curve_axes().len() > 1 {
            self.draw_legend(area, cr, plot, (r, g, b));
        }
    }

    /// Names the two curves when the vertical one is set separately.
    fn draw_legend(&self, area: &gtk::DrawingArea, cr: &Context, plot: &Plot, (r, g, b): (f64, f64, f64)) {
        let entries = [("Horizontal", HORIZONTAL_COLOR), ("Vertical", VERTICAL_COLOR)];
        let layouts: Vec<_> = entries.iter().map(|(name, _)| Self::label(area, name)).collect();
        // In the top right corner, where curves rarely are.
        let total: f64 = layouts.iter().map(|layout| 12.0 + f64::from(layout.pixel_size().0) + 14.0).sum();
        let mut x = plot.left + plot.width - total + 4.0;
        let y = plot.top + 8.0;
        for ((_, color), layout) in entries.iter().zip(&layouts) {
            let (width, height) = layout.pixel_size();
            cr.set_source_rgb(color.0, color.1, color.2);
            cr.arc(x + 4.0, y + f64::from(height) / 2.0, 4.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            cr.set_source_rgba(r, g, b, 0.75);
            cr.move_to(x + 12.0, y);
            pangocairo::functions::show_layout(cr, layout);
            x += 12.0 + f64::from(width) + 14.0;
        }
    }
}
