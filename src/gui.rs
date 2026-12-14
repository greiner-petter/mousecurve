//! Small settings window: pick a curve, tune it, see the plot, apply.

use crate::accel::{CapMode, Mode, Modifier};
use crate::config::{self, Config};
use eframe::egui;
use egui_plot::{Legend, Line, Plot, PlotPoints};
use std::time::{Duration, Instant};

pub fn run() -> anyhow::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([980.0, 640.0]).with_app_id("mousecurve"),
        ..Default::default()
    };
    eframe::run_native("mousecurve", options, Box::new(|_cc| Ok(Box::new(App::new()))))
        .map_err(|e| anyhow::anyhow!("{e}"))
}

struct App {
    saved: Config,
    cfg: Config,
    lut_text: String,
    devices_text: String,
    plot_max: f64,
    message: Option<(String, bool)>,
    daemon: String,
    last_status: Instant,
}

fn lut_to_text(lut: &[[f64; 2]]) -> String {
    lut.iter().map(|p| format!("{}, {}", p[0], p[1])).collect::<Vec<_>>().join("\n")
}

fn text_to_lut(s: &str) -> Result<Vec<[f64; 2]>, String> {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut it = l.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty());
            let x = it.next().and_then(|t| t.parse().ok());
            let y = it.next().and_then(|t| t.parse().ok());
            match (x, y) {
                (Some(x), Some(y)) => Ok([x, y]),
                _ => Err(format!("can't read lookup line \"{l}\" (expected: speed, value)")),
            }
        })
        .collect()
}

fn daemon_status() -> String {
    std::process::Command::new("systemctl")
        .args(["--user", "is-active", "mousecurve.service"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "unknown".into())
}

fn num(ui: &mut egui::Ui, label: &str, v: &mut f64, speed: f64, range: std::ops::RangeInclusive<f64>, tip: &str) {
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(tip);
        ui.add(egui::DragValue::new(v).speed(speed).range(range).max_decimals(4));
    });
}

impl App {
    fn new() -> Self {
        let (cfg, message) = match config::load() {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some((format!("{e:#}, using defaults"), true))),
        };
        Self {
            lut_text: lut_to_text(&cfg.profile.accel.lut),
            devices_text: cfg.devices.join(", "),
            saved: cfg.clone(),
            cfg,
            plot_max: 60.0,
            message,
            daemon: daemon_status(),
            last_status: Instant::now(),
        }
    }

    fn curve_controls(&mut self, ui: &mut egui::Ui) {
        let a = &mut self.cfg.profile.accel;
        egui::ComboBox::from_label("Curve").selected_text(a.mode.label()).show_ui(ui, |ui| {
            for m in Mode::ALL {
                ui.selectable_value(&mut a.mode, m, m.label());
            }
        });
        if a.mode != Mode::Noaccel {
            ui.checkbox(&mut a.gain, "Gain")
                .on_hover_text("Shape the slope of the output speed instead of the sensitivity (smoother, Raw Accel's default)");
        }
        ui.add_space(4.0);
        let cap_ui = |ui: &mut egui::Ui, a: &mut crate::accel::AccelArgs, out_label: &str| {
            egui::ComboBox::from_label("Cap type")
                .selected_text(match a.cap_mode {
                    CapMode::Output => "Output",
                    CapMode::Input => "Input",
                    CapMode::InputOutput => "Input & output",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut a.cap_mode, CapMode::Output, "Output");
                    ui.selectable_value(&mut a.cap_mode, CapMode::Input, "Input");
                    ui.selectable_value(&mut a.cap_mode, CapMode::InputOutput, "Input & output");
                });
            if a.cap_mode != CapMode::Output {
                num(ui, "Cap input", &mut a.cap[0], 0.1, 0.0..=1e4, "Input speed where the curve stops growing (0 = no cap)");
            }
            if a.cap_mode != CapMode::Input {
                num(ui, out_label, &mut a.cap[1], 0.01, 0.0..=100.0, "Highest sensitivity/gain (0 = no cap)");
            }
        };
        match a.mode {
            Mode::Noaccel => {
                ui.label("Plain sensitivity, no acceleration.");
            }
            Mode::Classic => {
                if a.cap_mode != CapMode::InputOutput {
                    num(ui, "Acceleration", &mut a.acceleration, 0.0005, 0.0..=10.0, "How quickly sensitivity rises with speed");
                }
                num(ui, "Exponent", &mut a.exponent_classic, 0.01, 1.01..=10.0, "2 = linear growth, higher = steeper");
                num(ui, "Input offset", &mut a.input_offset, 0.1, 0.0..=1e3, "Speed below which nothing changes");
                cap_ui(ui, a, "Cap output");
            }
            Mode::Natural => {
                num(ui, "Decay rate", &mut a.decay_rate, 0.005, 0.001..=10.0, "How fast it approaches the limit");
                num(ui, "Limit", &mut a.limit, 0.01, 0.0..=100.0, "Sensitivity it approaches at high speed");
                num(ui, "Input offset", &mut a.input_offset, 0.1, 0.0..=1e3, "Speed below which nothing changes");
            }
            Mode::Synchronous => {
                num(ui, "Motivity", &mut a.motivity, 0.01, 1.001..=100.0, "Sensitivity range: 1/motivity to motivity");
                num(ui, "Gamma", &mut a.gamma, 0.01, 0.01..=100.0, "How fast it moves through the range");
                num(ui, "Sync speed", &mut a.sync_speed, 0.1, 0.01..=1e3, "Speed where sensitivity is exactly 1");
                num(ui, "Smooth", &mut a.smooth, 0.01, 0.0..=1.0, "0 = hard clamp, higher = softer ends");
            }
            Mode::Motivity => {
                num(ui, "Growth rate", &mut a.growth_rate, 0.01, -10.0..=10.0, "Steepness of the sigmoid");
                num(ui, "Motivity", &mut a.motivity, 0.01, 1.001..=100.0, "Sensitivity range: 1/motivity to motivity");
                num(ui, "Midpoint", &mut a.midpoint, 0.1, 0.01..=1e3, "Speed of the sigmoid's middle");
            }
            Mode::Power => {
                if a.cap_mode != CapMode::InputOutput {
                    num(ui, "Scale", &mut a.scale, 0.005, 0.0001..=100.0, "Speed multiplier inside the power");
                }
                num(ui, "Exponent", &mut a.exponent_power, 0.005, 0.0001..=10.0, "Power applied to speed");
                num(ui, "Output offset", &mut a.output_offset, 0.01, 0.0..=100.0, "Minimum sensitivity");
                cap_ui(ui, a, "Cap output");
            }
            Mode::Jump => {
                num(ui, "Jump at speed", &mut a.cap[0], 0.1, 0.01..=1e3, "Speed of the step");
                num(ui, "Jump to", &mut a.cap[1], 0.01, 0.0..=100.0, "Sensitivity/gain after the step");
                num(ui, "Smooth", &mut a.smooth, 0.01, 0.0..=1.0, "Softness of the step");
            }
            Mode::Lookup => {
                ui.label(if a.gain { "One point per line: speed, output speed" } else { "One point per line: speed, sensitivity" });
                ui.add(egui::TextEdit::multiline(&mut self.lut_text).desired_rows(8).code_editor());
            }
        }
    }

    fn profile_controls(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.cfg.profile;
        num(ui, "Sensitivity", &mut p.sensitivity, 0.005, 0.001..=100.0, "Multiplies everything");
        num(ui, "Y/X ratio", &mut p.yx_ratio, 0.005, 0.01..=100.0, "Vertical sensitivity relative to horizontal");
        num(ui, "Mouse DPI", &mut p.input_dpi, 10.0, 0.0..=64000.0, "Normalizes speeds to 1000 DPI. 0 = off (Raw Accel's default)");
        num(ui, "Rotation °", &mut p.rotation_degrees, 0.1, -180.0..=180.0, "Rotates movement");
        ui.collapsing("Advanced", |ui| {
            num(ui, "Angle snap °", &mut p.angle_snap_degrees, 0.1, 0.0..=45.0, "Snaps near-straight movement to the axis");
            num(ui, "Lp norm", &mut p.lp_norm, 0.05, 0.1..=16.0, "How x and y combine into speed: 2 = euclidean, 16 = max");
            num(ui, "Left multiplier", &mut p.left_ratio, 0.005, 0.01..=10.0, "Extra multiplier for leftward movement");
            num(ui, "Up multiplier", &mut p.up_ratio, 0.005, 0.01..=10.0, "Extra multiplier for upward movement");
            num(ui, "Speed min", &mut p.speed_min, 0.1, 0.0..=1e4, "Input speed clamp (only with a max)");
            num(ui, "Speed max", &mut p.speed_max, 0.1, 0.0..=1e4, "Input speed clamp, 0 = off");
            num(ui, "Input smoothing (ms)", &mut p.input_smooth_halflife, 0.1, 0.0..=1e3, "Half-life for the speed the curve sees");
            num(ui, "Scale smoothing (ms)", &mut p.scale_smooth_halflife, 0.1, 0.0..=1e3, "Half-life for the sensitivity");
            num(ui, "Output smoothing (ms)", &mut p.output_smooth_halflife, 0.1, 0.0..=1e3, "Half-life for the output speed");
            num(ui, "Range weight X", &mut p.range_weights[0], 0.01, 0.0..=10.0, "How much of the curve applies horizontally");
            num(ui, "Range weight Y", &mut p.range_weights[1], 0.01, 0.0..=10.0, "How much of the curve applies vertically");
            num(ui, "Domain weight X", &mut p.domain_weights[0], 0.01, 0.0..=10.0, "Weight of horizontal speed");
            num(ui, "Domain weight Y", &mut p.domain_weights[1], 0.01, 0.0..=10.0, "Weight of vertical speed");
            num(ui, "Min report time (ms)", &mut p.time_min, 0.01, 0.01..=100.0, "Lower clamp for the time between reports");
            num(ui, "Max report time (ms)", &mut p.time_max, 1.0, 0.01..=1000.0, "Upper clamp for the time between reports");
            ui.horizontal(|ui| {
                ui.label("Only these mice").on_hover_text("Comma separated name parts, empty = every mouse");
                ui.text_edit_singleline(&mut self.devices_text);
            });
        });
    }

    fn sync_text_fields(&mut self) -> Result<(), String> {
        if self.cfg.profile.accel.mode == Mode::Lookup {
            self.cfg.profile.accel.lut = text_to_lut(&self.lut_text)?;
        }
        self.cfg.devices =
            self.devices_text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        self.cfg.profile.validate()
    }

    fn plot(&self, ui: &mut egui::Ui, valid: bool) {
        let max = self.plot_max;
        let n = 400;
        let (mut sens, mut gain) = (Vec::with_capacity(n), Vec::with_capacity(n));
        if valid {
            let m = Modifier::new(&self.cfg.profile);
            let s = self.cfg.profile.sensitivity;
            let f = |x: f64| m.curve_at(x) * s;
            for i in 1..=n {
                let x = max * i as f64 / n as f64;
                sens.push([x, f(x)]);
                let h = (x * 1e-3).max(1e-6);
                gain.push([x, ((x + h) * f(x + h) - (x - h).max(0.0) * f((x - h).max(1e-9))) / (x + h - (x - h).max(0.0))]);
            }
        }
        Plot::new("curve")
            .legend(Legend::default())
            .x_axis_label("input speed (counts/ms)")
            .y_axis_label("multiplier")
            .include_y(0.0)
            .include_x(0.0)
            .allow_scroll(false)
            .show(ui, |pui| {
                pui.line(Line::new("Sensitivity", PlotPoints::from(sens)).width(2.0));
                pui.line(Line::new("Gain", PlotPoints::from(gain)));
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.last_status.elapsed() > Duration::from_secs(2) {
            self.daemon = daemon_status();
            self.last_status = Instant::now();
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        let check = self.sync_text_fields();
        let dirty = self.cfg != self.saved;

        egui::Panel::left("settings").resizable(true).default_size(360.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Curve");
                self.curve_controls(ui);
                ui.separator();
                ui.heading("Profile");
                self.profile_controls(ui);
                ui.separator();
                ui.horizontal(|ui| {
                    let apply = ui.add_enabled(check.is_ok() && dirty, egui::Button::new("Apply"));
                    if apply.clicked() {
                        match config::save(&self.cfg) {
                            Ok(()) => {
                                self.saved = self.cfg.clone();
                                self.message = Some(("Saved, the daemon picks it up right away".into(), false));
                            }
                            Err(e) => self.message = Some((format!("{e:#}"), true)),
                        }
                    }
                    if ui.add_enabled(dirty, egui::Button::new("Revert")).clicked() {
                        self.cfg = self.saved.clone();
                        self.lut_text = lut_to_text(&self.cfg.profile.accel.lut);
                        self.devices_text = self.cfg.devices.join(", ");
                    }
                    if ui.button("Defaults").clicked() {
                        self.cfg = Config::default();
                        self.lut_text = lut_to_text(&self.cfg.profile.accel.lut);
                        self.devices_text.clear();
                    }
                });
                if let Err(e) = &check {
                    ui.colored_label(egui::Color32::LIGHT_RED, e);
                } else if let Some((m, err)) = &self.message {
                    ui.colored_label(if *err { egui::Color32::LIGHT_RED } else { egui::Color32::LIGHT_GREEN }, m);
                }
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                let (txt, col) = match self.daemon.as_str() {
                    "active" => ("daemon running", egui::Color32::LIGHT_GREEN),
                    s if s.is_empty() || s == "unknown" => ("daemon status unknown", egui::Color32::GRAY),
                    _ => ("daemon not running (systemctl --user enable --now mousecurve)", egui::Color32::LIGHT_RED),
                };
                ui.colored_label(col, txt);
                ui.separator();
                ui.label(if dirty { "unsaved changes" } else { "saved" });
                ui.separator();
                ui.label("plot up to");
                ui.add(egui::DragValue::new(&mut self.plot_max).speed(1.0).range(1.0..=2000.0).suffix(" counts/ms"));
            });
            self.plot(ui, check.is_ok());
        });
    }
}
