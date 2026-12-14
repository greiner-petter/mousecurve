use super::curve_graph::{CurveGraph, GraphView};
use super::document::Document;
use super::rows::{combo_row, group, icon_button, set_combo_labels, spin_row, switch_row};
use adw::prelude::*;
use mousecurve_core::{AccelArgs, Axis, CapMode, Mode, Profile};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Changed = Rc<dyn Fn()>;

struct CurveField {
    row: adw::SpinRow,
    read: fn(&AccelArgs) -> f64,
    write: fn(&mut AccelArgs, f64),
    shown: fn(&AccelArgs) -> bool,
}

struct ProfileField {
    row: adw::SpinRow,
    read: fn(&Profile) -> f64,
    write: fn(&mut Profile, f64),
}

pub struct CurvePage {
    page: adw::PreferencesPage,
    document: Rc<RefCell<Document>>,
    graph: Rc<CurveGraph>,
    refreshing: Cell<bool>,
    profile_row: adw::ComboRow,
    name_row: adw::EntryRow,
    remove_button: gtk::Button,
    separate_row: adw::SwitchRow,
    axis_row: adw::ComboRow,
    mode_row: adw::ComboRow,
    gain_row: adw::SwitchRow,
    cap_mode_row: adw::ComboRow,
    lookup_row: adw::EntryRow,
    curve_fields: Vec<CurveField>,
    profile_fields: Vec<ProfileField>,
}

fn is_capped(args: &AccelArgs) -> bool {
    matches!(args.mode, Mode::Classic | Mode::Power)
}

fn curve_fields() -> Vec<CurveField> {
    vec![
        CurveField {
            row: spin_row("Acceleration", "How quickly sensitivity rises", 0.0, 10.0, 0.001, 4),
            read: |a| a.acceleration,
            write: |a, v| a.acceleration = v,
            shown: |a| a.mode == Mode::Classic,
        },
        CurveField {
            row: spin_row("Exponent", "Shape of the rise", 1.0, 10.0, 0.05, 2),
            read: |a| a.exponent_classic,
            write: |a, v| a.exponent_classic = v,
            shown: |a| a.mode == Mode::Classic,
        },
        CurveField {
            row: spin_row("Scale", "Speed at which the curve reaches 1×", 0.0, 100.0, 0.01, 3),
            read: |a| a.scale,
            write: |a, v| a.scale = v,
            shown: |a| a.mode == Mode::Power,
        },
        CurveField {
            row: spin_row("Exponent", "Shape of the rise", 0.0, 1.0, 0.005, 3),
            read: |a| a.exponent_power,
            write: |a, v| a.exponent_power = v,
            shown: |a| a.mode == Mode::Power,
        },
        CurveField {
            row: spin_row("Decay rate", "How quickly the limit is approached", 0.0, 10.0, 0.005, 3),
            read: |a| a.decay_rate,
            write: |a, v| a.decay_rate = v,
            shown: |a| a.mode == Mode::Natural,
        },
        CurveField {
            row: spin_row("Limit", "Highest sensitivity", 1.0, 100.0, 0.05, 2),
            read: |a| a.limit,
            write: |a, v| a.limit = v,
            shown: |a| a.mode == Mode::Natural,
        },
        CurveField {
            row: spin_row("Gamma", "Steepness around the sync speed", 0.0, 10.0, 0.05, 2),
            read: |a| a.gamma,
            write: |a, v| a.gamma = v,
            shown: |a| a.mode == Mode::Synchronous,
        },
        CurveField {
            row: spin_row("Motivity", "Ratio between highest and lowest sensitivity", 1.0, 100.0, 0.05, 2),
            read: |a| a.motivity,
            write: |a, v| a.motivity = v,
            shown: |a| a.mode == Mode::Synchronous,
        },
        CurveField {
            row: spin_row("Sync speed", "Speed that keeps a sensitivity of 1×", 0.0, 1000.0, 0.1, 2),
            read: |a| a.sync_speed,
            write: |a, v| a.sync_speed = v,
            shown: |a| a.mode == Mode::Synchronous,
        },
        CurveField {
            row: spin_row("Smoothness", "0 is a hard step", 0.0, 1.0, 0.01, 2),
            read: |a| a.smooth,
            write: |a, v| a.smooth = v,
            shown: |a| matches!(a.mode, Mode::Jump | Mode::Synchronous),
        },
        CurveField {
            row: spin_row("Jump speed", "Input speed where the jump happens", 0.0, 1000.0, 0.1, 2),
            read: |a| a.cap.x,
            write: |a, v| a.cap.x = v,
            shown: |a| a.mode == Mode::Jump,
        },
        CurveField {
            row: spin_row("Jump sensitivity", "Sensitivity after the jump", 0.0, 100.0, 0.01, 3),
            read: |a| a.cap.y,
            write: |a, v| a.cap.y = v,
            shown: |a| a.mode == Mode::Jump,
        },
        CurveField {
            row: spin_row("Input offset", "Speed below which nothing accelerates", 0.0, 1000.0, 0.1, 2),
            read: |a| a.input_offset,
            write: |a, v| a.input_offset = v,
            shown: |a| matches!(a.mode, Mode::Classic | Mode::Natural),
        },
        CurveField {
            row: spin_row("Output offset", "Sensitivity added at zero speed", 0.0, 100.0, 0.01, 3),
            read: |a| a.output_offset,
            write: |a, v| a.output_offset = v,
            shown: |a| a.mode == Mode::Power,
        },
        CurveField {
            row: spin_row("Input cap", "Speed where the curve stops rising", 0.0, 1000.0, 0.1, 2),
            read: |a| a.cap.x,
            write: |a, v| a.cap.x = v,
            shown: |a| is_capped(a) && a.cap_mode != CapMode::Output,
        },
        CurveField {
            row: spin_row("Output cap", "Highest sensitivity, 0 for none", 0.0, 100.0, 0.01, 3),
            read: |a| a.cap.y,
            write: |a, v| a.cap.y = v,
            shown: |a| is_capped(a) && a.cap_mode != CapMode::Input,
        },
    ]
}

fn sensitivity_fields() -> Vec<ProfileField> {
    vec![
        ProfileField {
            row: spin_row("Output DPI", "1000 keeps the mouse at its own speed", 1.0, 100_000.0, 50.0, 0),
            read: |p| p.output_dpi,
            write: |p, v| p.output_dpi = v,
        },
        ProfileField {
            row: spin_row("Vertical ratio", "Vertical speed compared to horizontal", 0.01, 100.0, 0.01, 3),
            read: |p| p.yx_ratio,
            write: |p, v| p.yx_ratio = v,
        },
        ProfileField {
            row: spin_row("Leftward ratio", "Speed moving left compared to right", 0.01, 100.0, 0.01, 3),
            read: |p| p.lr_ratio,
            write: |p, v| p.lr_ratio = v,
        },
        ProfileField {
            row: spin_row("Upward ratio", "Speed moving up compared to down", 0.01, 100.0, 0.01, 3),
            read: |p| p.ud_ratio,
            write: |p, v| p.ud_ratio = v,
        },
        ProfileField {
            row: spin_row("Rotation", "Degrees", -180.0, 180.0, 0.5, 1),
            read: |p| p.rotation_degrees,
            write: |p, v| p.rotation_degrees = v,
        },
        ProfileField {
            row: spin_row("Angle snapping", "Degrees around the axes that snap to them", 0.0, 45.0, 0.5, 1),
            read: |p| p.snap_degrees,
            write: |p, v| p.snap_degrees = v,
        },
    ]
}

fn speed_fields() -> Vec<ProfileField> {
    vec![
        ProfileField {
            row: spin_row("Minimum speed", "Slower motion counts as this speed", 0.0, 1000.0, 0.1, 2),
            read: |p| p.speed_min,
            write: |p, v| p.speed_min = v,
        },
        ProfileField {
            row: spin_row("Maximum speed", "Faster motion counts as this speed, 0 for none", 0.0, 1000.0, 0.1, 2),
            read: |p| p.speed_max,
            write: |p, v| p.speed_max = v,
        },
        ProfileField {
            row: spin_row(
                "Distance norm",
                "2 is straight-line distance, 16 or more is the larger axis",
                0.1,
                64.0,
                0.1,
                1,
            ),
            read: |p| p.speed.lp_norm,
            write: |p, v| p.speed.lp_norm = v,
        },
        ProfileField {
            row: spin_row("Horizontal speed weight", "", 0.01, 100.0, 0.01, 2),
            read: |p| p.domain_weights.x,
            write: |p, v| p.domain_weights.x = v,
        },
        ProfileField {
            row: spin_row("Vertical speed weight", "", 0.01, 100.0, 0.01, 2),
            read: |p| p.domain_weights.y,
            write: |p, v| p.domain_weights.y = v,
        },
        ProfileField {
            row: spin_row("Horizontal acceleration weight", "", 0.0, 100.0, 0.01, 2),
            read: |p| p.range_weights.x,
            write: |p, v| p.range_weights.x = v,
        },
        ProfileField {
            row: spin_row("Vertical acceleration weight", "", 0.0, 100.0, 0.01, 2),
            read: |p| p.range_weights.y,
            write: |p, v| p.range_weights.y = v,
        },
        ProfileField {
            row: spin_row("Input smoothing", "Half-life in milliseconds", 0.0, 1000.0, 0.5, 1),
            read: |p| p.speed.input_smooth_halflife,
            write: |p, v| p.speed.input_smooth_halflife = v,
        },
        ProfileField {
            row: spin_row("Sensitivity smoothing", "Half-life in milliseconds", 0.0, 1000.0, 0.5, 1),
            read: |p| p.speed.scale_smooth_halflife,
            write: |p, v| p.speed.scale_smooth_halflife = v,
        },
        ProfileField {
            row: spin_row("Output smoothing", "Half-life in milliseconds", 0.0, 1000.0, 0.5, 1),
            read: |p| p.speed.output_smooth_halflife,
            write: |p, v| p.speed.output_smooth_halflife = v,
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

fn mode_labels() -> Vec<&'static str> {
    Mode::ALL.iter().map(|mode| mode.label()).collect()
}

fn cap_mode_labels() -> Vec<&'static str> {
    CapMode::ALL.iter().map(|mode| mode.label()).collect()
}

fn index_of<T: PartialEq>(all: &[T], value: &T) -> u32 {
    all.iter().position(|candidate| candidate == value).unwrap_or(0) as u32
}

impl CurvePage {
    pub fn new(document: Rc<RefCell<Document>>, changed: Changed) -> Rc<Self> {
        let graph = CurveGraph::new(Rc::clone(&document));
        let page = CurvePage {
            page: adw::PreferencesPage::new(),
            document,
            graph,
            refreshing: Cell::new(false),
            profile_row: combo_row("Profile", &[]),
            name_row: adw::EntryRow::builder().title("Name").show_apply_button(true).build(),
            remove_button: icon_button("user-trash-symbolic", "Remove this profile"),
            separate_row: switch_row(
                "Separate vertical curve",
                "Accelerate horizontal and vertical motion on their own",
            ),
            axis_row: combo_row("Editing", &["Horizontal curve", "Vertical curve"]),
            mode_row: combo_row("Curve", &mode_labels()),
            gain_row: switch_row("Gain", "Shape the change in speed instead of the sensitivity"),
            cap_mode_row: combo_row("Cap", &cap_mode_labels()),
            lookup_row: adw::EntryRow::builder().title("Points (speed,value; …)").show_apply_button(true).build(),
            curve_fields: curve_fields(),
            profile_fields: sensitivity_fields().into_iter().chain(speed_fields()).collect(),
        };
        let page = Rc::new(page);
        page.build(&changed);
        page.connect(&changed);
        page.refresh();
        page
    }

    pub fn widget(&self) -> &adw::PreferencesPage {
        &self.page
    }

    pub fn graph(&self) -> &Rc<CurveGraph> {
        &self.graph
    }

    fn build(self: &Rc<Self>, changed: &Changed) {
        let graph_group = adw::PreferencesGroup::new();
        let views = adw::ToggleGroup::new();
        for view in GraphView::ALL {
            views.add(adw::Toggle::builder().name(view.name()).label(view.label()).build());
        }
        views.set_active_name(Some(GraphView::Sensitivity.name()));
        views.set_halign(gtk::Align::Center);
        let weak = Rc::downgrade(self);
        views.connect_active_name_notify(move |views| {
            if let (Some(page), Some(view)) =
                (weak.upgrade(), views.active_name().and_then(|n| GraphView::from_name(&n)))
            {
                page.graph.set_view(view);
            }
        });
        let graph_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
        graph_box.append(&views);
        graph_box.append(self.graph.widget());
        graph_group.add(&graph_box);
        self.page.add(&graph_group);

        let profile_group = group("Profile");
        let add_button = icon_button("list-add-symbolic", "Add a profile");
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.append(&add_button);
        buttons.append(&self.remove_button);
        profile_group.set_header_suffix(Some(&buttons));
        profile_group.add(&self.profile_row);
        profile_group.add(&self.name_row);
        self.page.add(&profile_group);

        let weak = Rc::downgrade(self);
        let on_change = Rc::clone(changed);
        add_button.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.document.borrow_mut().add_profile();
                page.refresh();
                on_change();
            }
        });
        let weak = Rc::downgrade(self);
        let on_change = Rc::clone(changed);
        self.remove_button.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade()
                && page.document.borrow_mut().remove_profile()
            {
                page.refresh();
                on_change();
            }
        });

        let curve_group = group("Acceleration");
        curve_group.add(&self.separate_row);
        curve_group.add(&self.axis_row);
        curve_group.add(&self.mode_row);
        curve_group.add(&self.gain_row);
        curve_group.add(&self.cap_mode_row);
        for field in &self.curve_fields {
            curve_group.add(&field.row);
        }
        curve_group.add(&self.lookup_row);
        self.page.add(&curve_group);

        let sensitivity_group = group("Sensitivity");
        let speed_group = group("Speed");
        let speed_expander =
            adw::ExpanderRow::builder().title("Advanced").subtitle("Speed limits, weights and smoothing").build();
        let sensitivity_count = sensitivity_fields().len();
        for (index, field) in self.profile_fields.iter().enumerate() {
            if index < sensitivity_count {
                sensitivity_group.add(&field.row);
            } else {
                speed_expander.add_row(&field.row);
            }
        }
        speed_group.add(&speed_expander);
        self.page.add(&sensitivity_group);
        self.page.add(&speed_group);
    }

    fn connect(self: &Rc<Self>, changed: &Changed) {
        let edit = |page: &Rc<Self>, apply: Box<dyn Fn(&Self)>| {
            let weak = Rc::downgrade(page);
            let on_change = Rc::clone(changed);
            move || {
                if let Some(page) = weak.upgrade()
                    && !page.refreshing.get()
                {
                    apply(&page);
                    page.refresh();
                    on_change();
                }
            }
        };

        let select = edit(
            self,
            Box::new(|page| {
                let selected = page.profile_row.selected() as usize;
                let mut document = page.document.borrow_mut();
                if selected < document.settings.profiles.len() {
                    document.profile = selected;
                }
            }),
        );
        self.profile_row.connect_selected_notify(move |_| select());

        let rename = edit(
            self,
            Box::new(|page| {
                let accepted = page.document.borrow_mut().rename_profile(&page.name_row.text());
                if accepted { page.name_row.remove_css_class("error") } else { page.name_row.add_css_class("error") }
            }),
        );
        self.name_row.connect_apply(move |_| rename());

        let separate = edit(
            self,
            Box::new(|page| {
                page.document.borrow_mut().set_separate_axes(page.separate_row.is_active());
            }),
        );
        self.separate_row.connect_active_notify(move |_| separate());

        let axis = edit(
            self,
            Box::new(|page| {
                page.document.borrow_mut().axis = if page.axis_row.selected() == 1 { Axis::Y } else { Axis::X };
            }),
        );
        self.axis_row.connect_selected_notify(move |_| axis());

        let mode = edit(
            self,
            Box::new(|page| {
                let mode = Mode::ALL.get(page.mode_row.selected() as usize).copied().unwrap_or_default();
                page.edit_curve(|args| args.mode = mode);
            }),
        );
        self.mode_row.connect_selected_notify(move |_| mode());

        let gain = edit(
            self,
            Box::new(|page| {
                let gain = page.gain_row.is_active();
                page.edit_curve(|args| args.gain = gain);
            }),
        );
        self.gain_row.connect_active_notify(move |_| gain());

        let cap_mode = edit(
            self,
            Box::new(|page| {
                let cap_mode = CapMode::ALL.get(page.cap_mode_row.selected() as usize).copied().unwrap_or_default();
                page.edit_curve(|args| args.cap_mode = cap_mode);
            }),
        );
        self.cap_mode_row.connect_selected_notify(move |_| cap_mode());

        let lookup = edit(
            self,
            Box::new(|page| match parse_lookup(&page.lookup_row.text()) {
                Some(points) => {
                    page.lookup_row.remove_css_class("error");
                    page.edit_curve(|args| args.lookup_points = points);
                }
                None => page.lookup_row.add_css_class("error"),
            }),
        );
        self.lookup_row.connect_apply(move |_| lookup());

        for (index, field) in self.curve_fields.iter().enumerate() {
            let apply = edit(
                self,
                Box::new(move |page| {
                    let field = &page.curve_fields[index];
                    let value = field.row.value();
                    page.edit_curve(|args| (field.write)(args, value));
                }),
            );
            field.row.connect_value_notify(move |_| apply());
        }

        for (index, field) in self.profile_fields.iter().enumerate() {
            let apply = edit(
                self,
                Box::new(move |page| {
                    let field = &page.profile_fields[index];
                    (field.write)(page.document.borrow_mut().profile_mut(), field.row.value());
                }),
            );
            field.row.connect_value_notify(move |_| apply());
        }
    }

    fn edit_curve(&self, change: impl FnOnce(&mut AccelArgs)) {
        let mut document = self.document.borrow_mut();
        let axis = document.editing_axis();
        change(document.profile_mut().args_mut(axis));
    }

    pub fn refresh(&self) {
        self.refreshing.set(true);
        let document = self.document.borrow();
        let profile = document.profile();
        let axis = document.editing_axis();
        let args = profile.args(axis);
        set_combo_labels(&self.profile_row, &document.profile_names());
        self.profile_row.set_selected(document.profile as u32);
        if self.name_row.text() != profile.name {
            self.name_row.set_text(&profile.name);
        }
        self.remove_button.set_sensitive(document.settings.profiles.len() > 1);
        self.separate_row.set_active(!profile.speed.whole);
        self.axis_row.set_visible(!profile.speed.whole);
        self.axis_row.set_selected(if axis == Axis::Y { 1 } else { 0 });
        self.mode_row.set_selected(index_of(&Mode::ALL, &args.mode));
        self.gain_row.set_active(args.gain);
        self.gain_row.set_visible(args.mode != Mode::NoAccel);
        self.cap_mode_row.set_selected(index_of(&CapMode::ALL, &args.cap_mode));
        self.cap_mode_row.set_visible(is_capped(args));
        self.lookup_row.set_visible(args.mode == Mode::Lookup);
        if parse_lookup(&self.lookup_row.text()).as_ref() != Some(&args.lookup_points) {
            self.lookup_row.set_text(&lookup_text(&args.lookup_points));
        }
        for field in &self.curve_fields {
            field.row.set_value((field.read)(args));
            field.row.set_visible((field.shown)(args));
        }
        for field in &self.profile_fields {
            field.row.set_value((field.read)(profile));
        }
        drop(document);
        self.graph.redraw();
        self.refreshing.set(false);
    }
}
