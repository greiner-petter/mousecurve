use super::info;
use adw::prelude::*;

#[derive(Clone, Copy)]
pub struct Spec {
    pub title: &'static str,
    pub info: &'static str,
    pub range: (f64, f64),
    pub step: f64,
    pub digits: u32,
}

impl Spec {
    pub const fn new(title: &'static str, info: &'static str, range: (f64, f64), step: f64, digits: u32) -> Self {
        Self { title, info, range, step, digits }
    }

    pub fn format(&self, value: f64) -> String {
        format!("{value:.*}", self.digits as usize)
    }

    pub fn round(&self, value: f64) -> f64 {
        let scale = 10f64.powi(self.digits as i32);
        (value * scale).round() / scale
    }

    pub fn same(&self, a: f64, b: f64) -> bool {
        self.format(a) == self.format(b)
    }
}

pub fn info(text: &str) -> gtk::Button {
    info::button(text)
}

pub fn reset_button(default: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text(format!("Reset to {default}"))
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .visible(false)
        .build()
}

// Suffixes are packed after the row's own control, so the reset button moves
// to the front of that box to sit before the spin, switch or dropdown.
fn add_reset(row: &impl IsA<adw::ActionRow>, reset: &gtk::Button) {
    row.add_suffix(reset);
    if let Some(suffixes) = reset.parent().and_downcast::<gtk::Box>() {
        suffixes.reorder_child_after(reset, None::<&gtk::Widget>);
    }
}

pub fn spin_row(spec: &Spec, default: f64) -> adw::SpinRow {
    let (lower, upper) = spec.range;
    let adjustment = gtk::Adjustment::new(lower, lower, upper, spec.step, spec.step * 10.0, 0.0);
    let row =
        adw::SpinRow::builder().title(spec.title).adjustment(&adjustment).digits(spec.digits).numeric(true).build();
    let reset = reset_button(&spec.format(default));
    let target = row.clone();
    reset.connect_clicked(move |_| target.set_value(default));
    let spec = *spec;
    // Stepping adds float noise, like 1.5 - 0.1 - 0.1 = 1.2999999999999998, which would end up in the file.
    row.connect_value_notify(move |row| {
        let rounded = spec.round(row.value());
        if rounded != row.value() {
            row.set_value(rounded);
        }
    });
    let shown = reset.clone();
    row.connect_value_notify(move |row| shown.set_visible(!spec.same(row.value(), default)));
    add_reset(&row, &reset);
    row.add_suffix(&info(spec.info));
    row
}

pub fn switch_row(title: &str, help: &str, default: bool) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).build();
    let reset = reset_button(if default { "on" } else { "off" });
    let target = row.clone();
    reset.connect_clicked(move |_| target.set_active(default));
    let shown = reset.clone();
    row.connect_active_notify(move |row| shown.set_visible(row.is_active() != default));
    add_reset(&row, &reset);
    row.add_suffix(&info(help));
    row
}

pub fn combo_row(title: &str, help: &str, items: &[&str], default: u32) -> adw::ComboRow {
    let model = gtk::StringList::new(items);
    let row = adw::ComboRow::builder().title(title).model(&model).build();
    let reset = reset_button(items.get(default as usize).copied().unwrap_or_default());
    let target = row.clone();
    reset.connect_clicked(move |_| target.set_selected(default));
    let shown = reset.clone();
    row.connect_selected_notify(move |row| shown.set_visible(row.selected() != default));
    add_reset(&row, &reset);
    row.add_suffix(&info(help));
    row
}
