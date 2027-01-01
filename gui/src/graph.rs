use gtk::cairo::Context;
use gtk::glib;
use gtk::prelude::*;
use mousecurve_core::accel::{AccelArgs, Axis, CurvePoint, Mode, Profile, sample_curve};
use mousecurve_core::config::Config;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::fields::cap_speed_used;

type PointMoved = Box<dyn Fn(usize, f64, f64)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Sensitivity,
    OutputSpeed,
    Gain,
}

impl View {
    const ALL: [(View, &str, &str, &str); 3] = [
        (View::Sensitivity, "sensitivity", "Sensitivity", "How much each movement is multiplied"),
        (View::OutputSpeed, "output-speed", "Output Speed", "How fast the pointer moves for a given hand speed"),
        (View::Gain, "gain", "Gain", "How much the pointer speeds up when your hand speeds up"),
    ];

    fn value(self, point: &CurvePoint) -> f64 {
        match self {
            View::Sensitivity => point.sensitivity,
            View::OutputSpeed => point.output_speed,
            View::Gain => point.gain,
        }
    }

    fn format(self, value: f64) -> String {
        match self {
            View::Sensitivity => format!("{value:.2}×"),
            View::OutputSpeed => format!("{value:.1}"),
            View::Gain => format!("{value:.2}"),
        }
    }
}

const SAMPLES: u32 = 320;
const DEFAULT_SPEED_RANGE: f64 = 40.0;
const MARGIN_LEFT: f64 = 46.0;
const MARGIN_RIGHT: f64 = 18.0;
const MARGIN_TOP: f64 = 10.0;
const MARGIN_BOTTOM: f64 = 24.0;
const POINT_RADIUS: f64 = 5.5;
const POINT_REACH: f64 = 16.0;
const GRAY: (f64, f64, f64) = (0.55, 0.55, 0.55);
const DOT_FOLLOW: Duration = Duration::from_millis(30);
const DOT_LINGER: Duration = Duration::from_millis(700);
const DOT_FADE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Range {
    speed: f64,
    low: f64,
    high: f64,
    step: f64,
}

struct LiveDot {
    target: f64,
    shown: f64,
    last_sample: Instant,
    last_frame: Option<i64>,
}

pub struct Graph {
    card: gtk::Box,
    area: gtk::DrawingArea,
    value: gtk::Label,
    config: Rc<RefCell<Config>>,
    axis: Rc<Cell<Axis>>,
    view: Cell<View>,
    /// The speed under the pointer.
    reading: Cell<Option<f64>>,
    /// A lookup point on the move, and the range from before it moved.
    dragged: Cell<Option<(usize, Range)>>,
    point_moved: PointMoved,
    dot: RefCell<Option<LiveDot>>,
    /// Grows with the live speed until the mouse rests.
    live_range: Cell<f64>,
    ticking: Cell<bool>,
}

struct Plot {
    width: f64,
    height: f64,
    range: Range,
}

impl Plot {
    fn new(area: &gtk::DrawingArea, range: Range) -> Self {
        Self {
            width: (f64::from(area.width()) - MARGIN_LEFT - MARGIN_RIGHT).max(1.0),
            height: (f64::from(area.height()) - MARGIN_TOP - MARGIN_BOTTOM).max(1.0),
            range,
        }
    }

    fn bottom(&self) -> f64 {
        MARGIN_TOP + self.height
    }

    fn x(&self, speed: f64) -> f64 {
        MARGIN_LEFT + speed / self.range.speed * self.width
    }

    fn y(&self, value: f64) -> f64 {
        self.bottom() - (value - self.range.low) / (self.range.high - self.range.low) * self.height
    }

    fn speed(&self, x: f64) -> f64 {
        ((x - MARGIN_LEFT) / self.width).clamp(0.0, 1.0) * self.range.speed
    }

    fn value(&self, y: f64) -> f64 {
        let share = ((self.bottom() - y) / self.height).clamp(0.0, 1.0);
        self.range.low + share * (self.range.high - self.range.low)
    }
}

fn nice_ceiling(value: f64) -> f64 {
    if value <= 0.0 || !value.is_finite() {
        return 1.0;
    }
    let magnitude = 10f64.powf(value.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|step| step * magnitude).find(|c| *c >= value).unwrap_or(value)
}

fn ticks(low: f64, high: f64, step: f64) -> impl Iterator<Item = f64> {
    let first = (low / step - 1e-9).ceil() as i64;
    let last = (high / step + 1e-9).floor() as i64;
    (first..=last).map(move |i| i as f64 * step)
}

fn format_tick(value: f64, step: f64) -> String {
    let whole = |digits: i32| {
        let scaled = step * 10f64.powi(digits);
        (scaled - scaled.round()).abs() < 1e-6
    };
    let digits = (0..6).find(|&digits| whole(digits)).unwrap_or(6) as usize;
    format!("{value:.digits$}")
}

fn rgb(color: &gtk::gdk::RGBA) -> (f64, f64, f64) {
    (f64::from(color.red()), f64::from(color.green()), f64::from(color.blue()))
}

/// How far the speeds of a curve's settings reach.
fn speed_reach(args: &AccelArgs) -> f64 {
    let cap = if cap_speed_used(args) { args.cap.x } else { 0.0 };
    match args.mode {
        Mode::NoAccel => 0.0,
        Mode::Classic => cap.max(args.input_offset * 2.0),
        Mode::Natural => args.input_offset * 2.0,
        Mode::Synchronous => args.sync_speed * 2.0,
        Mode::Motivity => args.midpoint * 2.0,
        Mode::Power => cap,
        Mode::Jump => args.cap.x * 1.5,
        Mode::Lookup => args.lookup_points.last().map_or(0.0, |point| point[0]),
    }
}

fn args(profile: &Profile, axis: Axis) -> &AccelArgs {
    match axis {
        Axis::X => &profile.accel_x,
        Axis::Y => &profile.accel_y,
    }
}

/// What the graph shows of a curve's sensitivity: how strongly the curve counts, and the factor on top.
fn scaling(profile: &Profile, axis: Axis) -> (f64, f64) {
    match axis {
        Axis::X => (profile.range_weights.x, profile.sensitivity),
        Axis::Y => (profile.range_weights.y, profile.sensitivity * profile.yx_ratio),
    }
}

impl Graph {
    pub fn new(
        config: Rc<RefCell<Config>>,
        axis: Rc<Cell<Axis>>,
        point_moved: impl Fn(usize, f64, f64) + 'static,
    ) -> Rc<Self> {
        let views = adw::ToggleGroup::builder().halign(gtk::Align::Start).build();
        for (_, name, label, tooltip) in View::ALL {
            views.add(adw::Toggle::builder().name(name).label(label).tooltip(tooltip).build());
        }
        let area = gtk::DrawingArea::builder()
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Img)
            .css_classes(["accent"])
            .build();
        area.update_property(&[gtk::accessible::Property::Label("The curve by hand speed")]);
        let caption =
            gtk::Label::builder().label("Hand speed, counts/ms").css_classes(["caption", "dim-label"]).build();
        let value = gtk::Label::builder()
            .hexpand(true)
            .xalign(1.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["caption", "numeric"])
            .build();
        let footer = gtk::Box::builder().spacing(12).margin_start(MARGIN_LEFT as i32).margin_end(18).build();
        footer.append(&caption);
        footer.append(&value);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(12)
            .margin_bottom(12)
            .build();
        views.set_margin_start(12);
        content.append(&views);
        content.append(&area);
        content.append(&footer);
        let card = gtk::Box::builder().css_classes(["card"]).valign(gtk::Align::Start).build();
        card.append(&content);

        let graph = Rc::new(Self {
            card,
            area,
            value,
            config,
            axis,
            view: Cell::new(View::Sensitivity),
            reading: Cell::new(None),
            dragged: Cell::new(None),
            point_moved: Box::new(point_moved),
            dot: RefCell::new(None),
            live_range: Cell::new(0.0),
            ticking: Cell::new(false),
        });
        views.connect_active_name_notify(weak!(&graph, |graph, views| {
            let chosen = views.active_name();
            if let Some(&(view, ..)) = View::ALL.iter().find(|(_, name, ..)| Some(*name) == chosen.as_deref()) {
                graph.view.set(view);
                graph.redraw();
            }
        }));
        graph.connect_pointer();
        graph.area.set_draw_func(weak!(&graph, |graph, _, cr, _, _| {
            graph.draw(cr);
        }));
        graph
    }

    fn connect_pointer(self: &Rc<Self>) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(weak!(self, |graph, _, x, y| {
            if graph.dragged.get().is_none() {
                graph.area.set_cursor_from_name(graph.point_at(x, y).map(|_| "grab"));
                graph.read(Some(graph.plot().speed(x)));
            }
        }));
        motion.connect_leave(weak!(self, |graph, _| {
            if graph.dragged.get().is_none() {
                graph.read(None);
            }
        }));
        self.area.add_controller(motion);

        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(weak!(self, |graph, gesture, x, y| {
            let range = graph.range();
            graph.dragged.set(graph.point_at(x, y).map(|index| (index, range)));
            if graph.dragged.get().is_some() {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                graph.area.set_cursor_from_name(Some("grabbing"));
            }
        }));
        drag.connect_drag_update(weak!(self, |graph, gesture, dx, dy| {
            if let Some((x, y)) = gesture.start_point() {
                graph.drag_to(x + dx, y + dy);
            }
        }));
        drag.connect_drag_end(weak!(self, |graph, _, _, _| {
            if graph.dragged.take().is_some() {
                graph.area.set_cursor_from_name(None);
                graph.redraw();
            }
        }));
        self.area.add_controller(drag);
    }

    fn drag_to(&self, x: f64, y: f64) {
        let Some((index, range)) = self.dragged.get() else { return };
        let plot = Plot::new(&self.area, range);
        let (low, high) = self.room(index, &plot);
        let (speed, value) = (plot.speed(x).min(high).max(low), plot.value(y));
        let shown = if self.view.get() == View::OutputSpeed { value / speed } else { value };
        let (weight, factor) = scaling(&self.profile(), self.axis.get());
        let sensitivity = (shown / factor - 1.0) / weight + 1.0;
        if sensitivity.is_finite() {
            self.reading.set(Some(speed));
            (self.point_moved)(index, speed, sensitivity);
        }
    }

    /// The speeds where a point does not touch its neighbors.
    fn room(&self, index: usize, plot: &Plot) -> (f64, f64) {
        let profile = self.profile();
        let points = &args(&profile, self.axis.get()).lookup_points;
        let gap = 2.0 * POINT_RADIUS / plot.width * plot.range.speed;
        let low = index.checked_sub(1).map_or(gap / 2.0, |before| points[before][0] + gap);
        let high = points.get(index + 1).map_or(plot.range.speed, |after| after[0] - gap);
        (low, high)
    }

    pub fn set_height(&self, height: i32) {
        self.area.set_content_height(height);
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.card
    }

    fn profile(&self) -> std::cell::Ref<'_, Profile> {
        std::cell::Ref::map(self.config.borrow(), |config| config.profiles.current())
    }

    pub fn redraw(&self) {
        self.area.queue_draw();
        self.update_value();
    }

    fn read(&self, speed: Option<f64>) {
        if self.reading.replace(speed) != speed {
            self.redraw();
        }
    }

    fn probe(&self) -> Option<f64> {
        self.reading.get().or_else(|| self.dot.borrow().as_ref().map(|dot| dot.shown))
    }

    fn value_at(&self, profile: &Profile, axis: Axis, speed: f64) -> Option<f64> {
        let point = sample_curve(profile, axis, [speed]).into_iter().next()?;
        Some(self.view.get().value(&point)).filter(|value| value.is_finite())
    }

    fn update_value(&self) {
        let profile = self.profile();
        let text = match self.probe() {
            Some(speed) => self
                .value_at(&profile, self.axis.get(), speed)
                .map(|value| format!("{} at {speed:.1}", self.view.get().format(value))),
            None if profile.speed.whole => None,
            None => Some(match self.axis.get() {
                Axis::X => "Vertical in gray".to_owned(),
                Axis::Y => "Horizontal in gray".to_owned(),
            }),
        };
        self.value.set_label(&text.unwrap_or_default());
    }

    /// Lookup points, where the graph shows them.
    fn points(&self, profile: &Profile) -> Vec<(f64, f64)> {
        let args = args(profile, self.axis.get());
        if args.mode != Mode::Lookup || self.view.get() == View::Gain {
            return Vec::new();
        }
        let (weight, factor) = scaling(profile, self.axis.get());
        args.lookup_points
            .iter()
            .map(|&[speed, value]| {
                let sensitivity = if args.gain { value / speed } else { value };
                let shown = (1.0 + (sensitivity - 1.0) * weight) * factor;
                (speed, if self.view.get() == View::OutputSpeed { shown * speed } else { shown })
            })
            .collect()
    }

    fn point_at(&self, x: f64, y: f64) -> Option<usize> {
        let plot = self.plot();
        let distance = |(speed, value): (f64, f64)| (plot.x(speed) - x).hypot(plot.y(value) - y);
        self.points(&self.profile())
            .into_iter()
            .map(distance)
            .enumerate()
            .filter(|(_, distance)| *distance <= POINT_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    fn plot(&self) -> Plot {
        Plot::new(&self.area, self.range())
    }

    fn range(&self) -> Range {
        if let Some((_, range)) = self.dragged.get() {
            return range;
        }
        let profile = self.profile();
        let axes = profile.curve_axes();
        let reach = axes.iter().map(|&axis| speed_reach(args(&profile, axis))).fold(0.0, f64::max);
        let wanted = reach.max(profile.speed_min * 2.0).max(profile.speed_max * 1.25).max(self.live_range.get());
        let speed = if wanted > DEFAULT_SPEED_RANGE { nice_ceiling(wanted) } else { DEFAULT_SPEED_RANGE };

        // Below the lowest speed that counts, the sensitivity of ever slower movement has no end.
        let slowest = profile.speed_min.min(speed);
        let speeds = (0..=SAMPLES / 4).map(|i| slowest + (speed - slowest) * f64::from(i) / f64::from(SAMPLES / 4));
        let (mut low, mut high): (f64, f64) = (0.0, if self.view.get() == View::OutputSpeed { 1.0 } else { 1.5 });
        for &axis in axes {
            for point in sample_curve(&profile, axis, speeds.clone()) {
                let value = self.view.get().value(&point);
                if value.is_finite() {
                    low = low.min(value * 1.1);
                    high = high.max(value * 1.1);
                }
            }
        }
        let step = nice_ceiling((high - low) / 5.0);
        Range { speed, low: (low / step).floor() * step, high: (high / step).ceil() * step, step }
    }

    pub fn show_live_speed(self: &Rc<Self>, speed: f64) {
        self.live_range.set(self.live_range.get().max(speed * 1.1));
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

    fn animate(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.area.add_tick_callback(move |_, clock| {
            let Some(graph) = weak.upgrade() else { return glib::ControlFlow::Break };
            let rests = graph.dot.borrow_mut().as_mut().is_none_or(|dot| {
                let frame = clock.frame_time();
                let elapsed = dot.last_frame.map_or(0.0, |last| (frame - last) as f64 / 1e6);
                dot.last_frame = Some(frame);
                dot.shown += (dot.target - dot.shown) * (1.0 - (-elapsed / DOT_FOLLOW.as_secs_f64()).exp());
                dot.last_sample.elapsed() > DOT_LINGER + DOT_FADE
            });
            if rests {
                graph.dot.take();
                graph.live_range.set(0.0);
                graph.ticking.set(false);
            }
            graph.redraw();
            if rests { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
    }

    fn probe_opacity(&self) -> f64 {
        match self.dot.borrow().as_ref() {
            Some(dot) if self.reading.get().is_none() => {
                let fading = dot.last_sample.elapsed().saturating_sub(DOT_LINGER);
                1.0 - (fading.as_secs_f64() / DOT_FADE.as_secs_f64()).min(1.0)
            }
            _ => 1.0,
        }
    }

    fn draw(&self, cr: &Context) {
        let plot = self.plot();
        let profile = self.profile();
        let foreground = rgb(&self.card.color());
        let color = if self.config.borrow().active { rgb(&self.area.color()) } else { GRAY };
        // The card's color in the dark and the light style.
        let surface = if adw::StyleManager::default().is_dark() { (0.21, 0.21, 0.21) } else { (1.0, 1.0, 1.0) };
        self.draw_grid(cr, &plot, foreground);

        let solid = |(r, g, b): (f64, f64, f64), opacity: f64| cr.set_source_rgba(r, g, b, opacity);
        let disc = |x: f64, y: f64, radius: f64| {
            cr.arc(x, y, radius, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        };
        cr.save().ok();
        cr.rectangle(MARGIN_LEFT, 0.0, plot.width + MARGIN_RIGHT, plot.bottom());
        cr.clip();
        let speeds = (0..=SAMPLES).map(|i| plot.range.speed * f64::from(i) / f64::from(SAMPLES));
        let chosen = self.axis.get();
        let others = profile.curve_axes().iter().copied().filter(|&axis| axis != chosen);
        for axis in others.chain([chosen]) {
            for point in sample_curve(&profile, axis, speeds.clone()) {
                let value = self.view.get().value(&point);
                if value.is_finite() {
                    cr.line_to(plot.x(point.input_speed), plot.y(value));
                }
            }
            if axis == chosen {
                solid(color, 1.0)
            } else {
                solid(foreground, 0.35)
            }
            cr.set_line_width(2.5);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            let _ = cr.stroke();
        }
        if let Some(speed) = self.probe() {
            let opacity = self.probe_opacity();
            let x = plot.x(speed);
            solid(foreground, 0.3 * opacity);
            cr.set_line_width(1.0);
            cr.move_to(x.round() + 0.5, MARGIN_TOP);
            cr.line_to(x.round() + 0.5, plot.bottom());
            let _ = cr.stroke();
            if let Some(value) = self.value_at(&profile, chosen, speed) {
                solid(surface, opacity);
                disc(x, plot.y(value), 6.5);
                solid(color, opacity);
                disc(x, plot.y(value), 4.0);
            }
        }
        for (speed, value) in self.points(&profile) {
            let (x, y) = (plot.x(speed), plot.y(value));
            solid(surface, 1.0);
            disc(x, y, POINT_RADIUS + 2.0);
            solid(color, 1.0);
            disc(x, y, POINT_RADIUS);
        }
        cr.restore().ok();
    }

    fn label(&self, text: &str) -> gtk::pango::Layout {
        let layout = self.area.create_pango_layout(Some(text));
        let attributes = gtk::pango::AttrList::new();
        attributes.insert(gtk::pango::AttrFloat::new_scale(0.82));
        attributes.insert(gtk::pango::AttrFontFeatures::new("tnum"));
        layout.set_attributes(Some(&attributes));
        layout
    }

    fn draw_grid(&self, cr: &Context, plot: &Plot, (r, g, b): (f64, f64, f64)) {
        let Range { speed, low, high, step } = plot.range;
        cr.set_line_width(1.0);
        for value in ticks(low, high, step) {
            let y = plot.y(value);
            cr.set_source_rgba(r, g, b, if value == 0.0 { 0.25 } else { 0.08 });
            cr.move_to(MARGIN_LEFT, y.round() + 0.5);
            cr.line_to(MARGIN_LEFT + plot.width, y.round() + 0.5);
            let _ = cr.stroke();
            let layout = self.label(&format_tick(value, step));
            let (width, height) = layout.pixel_size();
            cr.set_source_rgba(r, g, b, 0.55);
            cr.move_to(MARGIN_LEFT - f64::from(width) - 8.0, y - f64::from(height) / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
        let speed_step = nice_ceiling(speed / 5.0);
        for value in ticks(0.0, speed, speed_step) {
            let layout = self.label(&format_tick(value, speed_step));
            let (width, _) = layout.pixel_size();
            cr.set_source_rgba(r, g, b, 0.55);
            cr.move_to(plot.x(value) - f64::from(width) / 2.0, plot.bottom() + 5.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
    }
}
