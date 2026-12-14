use super::document::Document;
use gtk::cairo::Context;
use gtk::prelude::*;
use mousecurve_core::{Axis, CurvePoint, sample_curve};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphView {
    Sensitivity,
    Velocity,
    Gain,
}

impl GraphView {
    pub const ALL: [GraphView; 3] = [GraphView::Sensitivity, GraphView::Velocity, GraphView::Gain];

    pub fn name(self) -> &'static str {
        match self {
            GraphView::Sensitivity => "sensitivity",
            GraphView::Velocity => "velocity",
            GraphView::Gain => "gain",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GraphView::Sensitivity => "Sensitivity",
            GraphView::Velocity => "Velocity",
            GraphView::Gain => "Gain",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.name() == name)
    }

    fn value(self, point: &CurvePoint) -> f64 {
        match self {
            GraphView::Sensitivity => point.sensitivity,
            GraphView::Velocity => point.output_speed,
            GraphView::Gain => point.gain,
        }
    }
}

const SAMPLES: u32 = 240;
const DEFAULT_SPEED_RANGE: f64 = 40.0;
const MARGIN_LEFT: f64 = 52.0;
const MARGIN_BOTTOM: f64 = 30.0;
const MARGIN_TOP: f64 = 12.0;
const MARGIN_RIGHT: f64 = 16.0;
const GRID_LINES: u32 = 5;
const VERTICAL_CURVE_COLOR: (f64, f64, f64) = (0.9, 0.38, 0.0);

pub struct CurveGraph {
    area: gtk::DrawingArea,
    view: Cell<GraphView>,
    speed_range: Cell<f64>,
    live_speed: Cell<Option<f64>>,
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
    [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|step| step * magnitude)
        .find(|candidate| *candidate >= value)
        .unwrap_or(value)
}

fn format_tick(value: f64) -> String {
    if value >= 10.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

impl CurveGraph {
    pub fn new(document: Rc<RefCell<Document>>) -> Rc<Self> {
        let area = gtk::DrawingArea::builder().content_height(280).hexpand(true).build();
        area.add_css_class("card");
        let graph = Rc::new(Self {
            area,
            view: Cell::new(GraphView::Sensitivity),
            speed_range: Cell::new(DEFAULT_SPEED_RANGE),
            live_speed: Cell::new(None),
        });
        let weak = Rc::downgrade(&graph);
        graph.area.set_draw_func(move |area, cr, width, height| {
            if let Some(graph) = weak.upgrade() {
                graph.draw(area, cr, f64::from(width), f64::from(height), &document.borrow());
            }
        });
        graph
    }

    pub fn widget(&self) -> &gtk::DrawingArea {
        &self.area
    }

    pub fn set_view(&self, view: GraphView) {
        self.view.set(view);
        self.area.queue_draw();
    }

    pub fn redraw(&self) {
        self.area.queue_draw();
    }

    pub fn show_live_speed(&self, speed: f64) {
        if speed * 1.15 > self.speed_range.get() {
            self.speed_range.set(nice_ceiling(speed * 1.15));
        }
        self.live_speed.set(Some(speed));
        self.area.queue_draw();
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &Context, width: f64, height: f64, document: &Document) {
        let profile = document.profile();
        let view = self.view.get();
        let max_x = self.speed_range.get();
        let speeds: Vec<f64> = (0..=SAMPLES).map(|i| max_x * f64::from(i) / f64::from(SAMPLES)).collect();
        let curves: Vec<(Axis, Vec<CurvePoint>)> = profile
            .curve_axes()
            .iter()
            .map(|&axis| (axis, sample_curve(profile, axis, speeds.iter().copied())))
            .collect();
        let highest = curves
            .iter()
            .flat_map(|(_, points)| points.iter().map(|point| view.value(point)))
            .filter(|value| value.is_finite())
            .fold(0.0f64, f64::max);
        let floor = if view == GraphView::Velocity { 1.0 } else { 1.5 };
        let plot = Plot {
            left: MARGIN_LEFT,
            top: MARGIN_TOP,
            width: (width - MARGIN_LEFT - MARGIN_RIGHT).max(1.0),
            height: (height - MARGIN_TOP - MARGIN_BOTTOM).max(1.0),
            max_x,
            max_y: nice_ceiling((highest * 1.1).max(floor)),
        };
        let foreground = area.color();
        let accent = adw::StyleManager::default().accent_color_rgba();
        self.draw_grid(cr, &plot, &foreground);
        for (axis, points) in &curves {
            match axis {
                Axis::X => {
                    cr.set_source_rgb(f64::from(accent.red()), f64::from(accent.green()), f64::from(accent.blue()))
                }
                Axis::Y => cr.set_source_rgb(VERTICAL_CURVE_COLOR.0, VERTICAL_CURVE_COLOR.1, VERTICAL_CURVE_COLOR.2),
            }
            cr.set_line_width(2.5);
            for (i, point) in points.iter().enumerate() {
                let (x, y) = plot.point(point.input_speed, view.value(point).clamp(0.0, plot.max_y));
                if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
            }
            let _ = cr.stroke();
        }
        if let Some(speed) = self.live_speed.get() {
            let speed = speed.min(max_x);
            if let Some(point) = sample_curve(profile, Axis::X, [speed]).first() {
                let (x, y) = plot.point(speed, view.value(point).clamp(0.0, plot.max_y));
                cr.set_source_rgb(f64::from(accent.red()), f64::from(accent.green()), f64::from(accent.blue()));
                cr.arc(x, y, 5.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
        }
    }

    fn draw_grid(&self, cr: &Context, plot: &Plot, foreground: &gtk::gdk::RGBA) {
        let (r, g, b) = (f64::from(foreground.red()), f64::from(foreground.green()), f64::from(foreground.blue()));
        cr.set_line_width(1.0);
        cr.set_font_size(11.0);
        for i in 0..=GRID_LINES {
            let fraction = f64::from(i) / f64::from(GRID_LINES);
            let (x, _) = plot.point(plot.max_x * fraction, 0.0);
            let (_, y) = plot.point(0.0, plot.max_y * fraction);
            cr.set_source_rgba(r, g, b, 0.12);
            cr.move_to(x.round() + 0.5, plot.top);
            cr.line_to(x.round() + 0.5, plot.top + plot.height);
            cr.move_to(plot.left, y.round() + 0.5);
            cr.line_to(plot.left + plot.width, y.round() + 0.5);
            let _ = cr.stroke();
            cr.set_source_rgba(r, g, b, 0.6);
            let x_label = format_tick(plot.max_x * fraction);
            if let Ok(extents) = cr.text_extents(&x_label) {
                cr.move_to(x - extents.width() / 2.0, plot.top + plot.height + 18.0);
                let _ = cr.show_text(&x_label);
            }
            let y_label = format_tick(plot.max_y * fraction);
            if let Ok(extents) = cr.text_extents(&y_label) {
                cr.move_to(plot.left - extents.width() - 8.0, y + extents.height() / 2.0);
                let _ = cr.show_text(&y_label);
            }
        }
    }
}
