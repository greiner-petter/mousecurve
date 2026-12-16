//! The small (i) button that explains a setting without cluttering its row.

use adw::prelude::*;

pub struct Info {
    pub button: gtk::MenuButton,
    label: gtk::Label,
}

impl Info {
    pub fn new(text: &str) -> Self {
        let label = gtk::Label::builder()
            .label(text)
            .wrap(true)
            .max_width_chars(36)
            .xalign(0.0)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        let button = gtk::MenuButton::builder()
            .icon_name("help-about-symbolic")
            .tooltip_text("More Information")
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular"])
            .popover(&gtk::Popover::builder().child(&label).build())
            .build();
        Self { button, label }
    }

    pub fn set_text(&self, text: &str) {
        self.label.set_label(text);
    }
}

/// Adds an (i) button with `text` to the end of `row`.
pub fn add(row: &impl IsA<adw::ActionRow>, text: &str) {
    row.add_suffix(&Info::new(text).button);
}
