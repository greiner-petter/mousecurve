use adw::prelude::*;
use gtk::accessible::Property;
use gtk::glib;

const SLIDER_WIDTH: i32 = 110;

#[derive(Clone, Copy)]
pub struct Spec {
    pub title: &'static str,
    pub info: &'static str,
    pub range: (f64, f64),
    /// The values people usually want; the number beside it reaches the whole range.
    pub slider: Option<(f64, f64)>,
    pub step: f64,
    pub digits: u32,
}

impl Spec {
    pub const fn new(title: &'static str, info: &'static str, range: (f64, f64), step: f64, digits: u32) -> Self {
        Self { title, info, range, slider: None, step, digits }
    }

    pub const fn slider(self, low: f64, high: f64) -> Self {
        Self { slider: Some((low, high)), ..self }
    }

    fn format(&self, value: f64) -> String {
        format!("{value:.*}", self.digits as usize)
    }

    fn round(&self, value: f64) -> f64 {
        let scale = 10f64.powi(self.digits as i32);
        (value * scale).round() / scale
    }

    pub fn same(&self, a: f64, b: f64) -> bool {
        self.format(a) == self.format(b)
    }
}

/// Scrolling the page would change whichever value the pointer passes.
fn ignore_scrolling(widget: &impl IsA<gtk::Widget>) {
    let controllers = widget.observe_controllers();
    let scrolling: Vec<gtk::EventControllerScroll> =
        controllers.iter::<glib::Object>().flatten().filter_map(|controller| controller.downcast().ok()).collect();
    for controller in &scrolling {
        widget.remove_controller(controller);
    }
}

#[derive(Clone)]
pub struct Number {
    pub spin: gtk::SpinButton,
    spec: Spec,
}

impl Number {
    pub fn new(spec: Spec) -> Self {
        let (low, high) = spec.range;
        let adjustment = gtk::Adjustment::new(low, low, high, spec.step, spec.step * 10.0, 0.0);
        let spin = gtk::SpinButton::builder()
            .adjustment(&adjustment)
            .digits(spec.digits)
            .numeric(true)
            .width_chars(6)
            .max_width_chars(6)
            .xalign(1.0)
            .valign(gtk::Align::Center)
            .build();
        spin.update_property(&[Property::Label(spec.title), Property::Description(spec.info)]);
        ignore_scrolling(&spin);
        // Stepping adds float noise, like 1.5 - 0.1 - 0.1 = 1.2999999999999998, which would end up in the file.
        spin.connect_value_changed(move |spin| {
            let rounded = spec.round(spin.value());
            if rounded != spin.value() {
                spin.set_value(rounded);
            }
        });
        Self { spin, spec }
    }

    pub fn set_range(&self, low: f64, high: f64) {
        self.spin.set_range(low, high);
    }

    /// The settings files accept more than the app offers, so the range makes room for what they say.
    pub fn show(&self, value: f64) {
        let (low, high) = self.spec.range;
        self.set_range(low.min(value), high.max(value));
        self.spin.set_value(value);
    }

    pub fn connect_changed(&self, changed: impl Fn(f64) + 'static) {
        self.spin.connect_value_changed(move |spin| changed(spin.value()));
    }
}

pub struct NumberRow {
    pub row: adw::ActionRow,
    slider: Option<gtk::Scale>,
    number: Number,
}

impl NumberRow {
    pub fn new(spec: Spec, default: f64) -> Self {
        let row = adw::ActionRow::builder().title(spec.title).tooltip_text(spec.info).build();
        let number = Number::new(spec);
        let spin = &number.spin;
        let reset = reset_button(&spec.format(default));
        row.add_suffix(&reset);
        let target = spin.clone();
        reset.connect_clicked(move |_| target.set_value(default));
        spin.connect_value_changed(move |spin| reset.set_visible(!spec.same(spin.value(), default)));
        let slider = spec.slider.map(|(low, high)| {
            let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, low, high, spec.step);
            slider.set_width_request(SLIDER_WIDTH);
            slider.set_valign(gtk::Align::Center);
            slider.update_property(&[Property::Label(spec.title), Property::Description(spec.info)]);
            ignore_scrolling(&slider);
            let target = spin.clone();
            slider.connect_value_changed(move |slider| {
                if !spec.same(slider.value(), target.value().clamp(low, high)) {
                    target.set_value(spec.round(slider.value()));
                }
            });
            row.add_suffix(&slider);
            let shown = slider.clone();
            spin.connect_value_changed(move |spin| shown.set_value(spin.value()));
            slider
        });
        row.add_suffix(spin);
        row.set_activatable_widget(Some(spin));
        Self { row, slider, number }
    }

    pub fn show(&self, value: f64) {
        self.number.show(value);
    }

    pub fn show_slider(&self, visible: bool) {
        if let Some(slider) = &self.slider {
            slider.set_visible(visible);
        }
    }

    pub fn connect_changed(&self, changed: impl Fn(f64) + 'static) {
        self.number.connect_changed(changed);
    }
}

fn reset_button(default: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text(format!("Reset to {default}"))
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .visible(false)
        .build()
}
