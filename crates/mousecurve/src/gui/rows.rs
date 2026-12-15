use adw::prelude::*;

pub fn spin_row(title: &str, subtitle: &str, lower: f64, upper: f64, step: f64, digits: u32) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(lower, upper, step);
    row.set_title(title);
    row.set_subtitle(subtitle);
    row.set_digits(digits);
    row.set_numeric(true);
    row
}

pub fn switch_row(title: &str, subtitle: &str) -> adw::SwitchRow {
    adw::SwitchRow::builder().title(title).subtitle(subtitle).build()
}

pub fn combo_row(title: &str, labels: &[&str]) -> adw::ComboRow {
    adw::ComboRow::builder().title(title).model(&gtk::StringList::new(labels)).build()
}

/// Replaces the row's choices only when they differ. Swapping the model from
/// inside the row's own selected handler sends GTK into an endless loop of
/// selection changes, so an unchanged list must leave the model alone.
pub fn set_combo_labels(row: &adw::ComboRow, labels: &[String]) {
    let current = row.model().and_downcast::<gtk::StringList>();
    let unchanged = current.is_some_and(|list| {
        list.n_items() as usize == labels.len()
            && labels.iter().enumerate().all(|(index, label)| list.string(index as u32).is_some_and(|s| s == *label))
    });
    if !unchanged {
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        row.set_model(Some(&gtk::StringList::new(&labels)));
    }
}

/// Selects `index` without a needless selected notification.
pub fn select(row: &adw::ComboRow, index: u32) {
    if row.selected() != index {
        row.set_selected(index);
    }
}

pub fn group(title: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder().title(title).build()
}

pub fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button
}
