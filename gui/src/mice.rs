use super::controls::{Spec, info, spin_row};
use adw::prelude::*;
use mousecurve_core::config::{Config, MouseIdentity, MouseSettings};
use mousecurve_core::engine::Mouse;
use std::cell::RefCell;
use std::rc::Rc;

type Save = Rc<dyn Fn()>;

const DPI: Spec = Spec::new(
    "DPI",
    "Lets one curve feel the same on mice with different sensors; 0 if unknown.",
    (0.0, 100_000.0),
    100.0,
    0,
);
const POLLING_RATE: Spec = Spec::new("Polling Rate", "Reports per second; 0 measures it.", (0.0, 8_000.0), 125.0, 0);

struct Entry {
    identity: MouseIdentity,
    connected: bool,
}

fn entries(settings: &Config, connected: &[Mouse]) -> Vec<Entry> {
    let connected = connected.iter().map(|mouse| (&mouse.identity, true));
    let configured = settings.mice.iter().map(|mouse| (&mouse.identity, false));
    let mut entries: Vec<Entry> = Vec::new();
    for (identity, connected) in connected.chain(configured) {
        if !entries.iter().any(|entry| entry.identity.same_model(identity)) {
            entries.push(Entry { identity: identity.clone(), connected });
        }
    }
    entries
}

fn mouse_row(entry: Entry, settings: &Rc<RefCell<Config>>, save: &Save) -> adw::ExpanderRow {
    let identity = entry.identity;
    let current = settings.borrow().mouse(&identity).cloned();
    let title = if identity.name.is_empty() {
        format!("Mouse {:04x}:{:04x}", identity.vendor, identity.product)
    } else {
        identity.name.clone()
    };
    let state = if entry.connected { "Connected" } else { "Not connected" };
    let row = adw::ExpanderRow::builder()
        .title(&title)
        .subtitle(format!("{state} · {:04x}:{:04x}", identity.vendor, identity.product))
        .show_enable_switch(true)
        .enable_expansion(current.as_ref().is_none_or(|mouse| mouse.enabled))
        .build();
    let current = current.unwrap_or_default();
    let dpi = spin_row(&DPI, 0.0);
    dpi.set_value(f64::from(current.dpi));
    let rate = spin_row(&POLLING_RATE, 0.0);
    rate.set_value(f64::from(current.polling_rate));
    row.add_row(&dpi);
    row.add_row(&rate);

    let identity = Rc::new(identity);
    let edit = {
        let settings = Rc::clone(settings);
        let save = Rc::clone(save);
        Rc::new(move |change: &dyn Fn(&mut MouseSettings)| {
            change(settings.borrow_mut().mouse_mut(&identity));
            save();
        })
    };
    let on_enable = Rc::clone(&edit);
    row.connect_enable_expansion_notify(move |row| {
        let enabled = row.enables_expansion();
        on_enable(&|mouse| mouse.enabled = enabled);
    });
    let on_dpi = Rc::clone(&edit);
    dpi.connect_value_notify(move |row| on_dpi(&|mouse| mouse.dpi = row.value() as u32));
    rate.connect_value_notify(move |row| edit(&|mouse| mouse.polling_rate = row.value() as u32));
    row
}

pub fn present(parent: &impl IsA<gtk::Widget>, settings: Rc<RefCell<Config>>, connected: &[Mouse], save: Save) {
    let group = adw::PreferencesGroup::builder()
        .title("Mice")
        .header_suffix(&info("Switch a mouse off to leave it as your desktop sets it."))
        .build();
    let list = entries(&settings.borrow(), connected);
    if list.is_empty() {
        group.set_description(Some("No mice have mousecurve attached"));
    }
    for entry in list {
        group.add(&mouse_row(entry, &settings, &save));
    }
    let clamp = adw::Clamp::builder()
        .child(&group)
        .width_request(360)
        .margin_top(12)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    // A preferences page's scrolled window asks for almost no height, so the
    // dialog would start small and scroll; this one asks for its content.
    let scroller = gtk::ScrolledWindow::builder()
        .child(&clamp)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();
    let view = adw::ToolbarView::builder().content(&scroller).build();
    view.add_top_bar(&adw::HeaderBar::new());
    let dialog = adw::Dialog::builder().title("Devices").child(&view).follows_content_size(true).build();
    dialog.present(Some(parent));
}
