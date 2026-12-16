//! The Mice & Startup dialog: settings that belong to this computer and stay
//! the same whichever profile is active.

use super::service;
use adw::prelude::*;
use mousecurve::config::{MouseIdentity, Settings};
use mousecurve::ipc;
use std::cell::RefCell;
use std::rc::Rc;

type Save = Rc<dyn Fn()>;

struct Entry {
    identity: MouseIdentity,
    connected: bool,
}

/// Connected mice first, then mice that have settings but are not plugged in.
fn entries(settings: &Settings, connected: &[ipc::Mouse]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = connected
        .iter()
        .map(|mouse| Entry {
            identity: MouseIdentity { vendor: mouse.vendor, product: mouse.product, name: mouse.name.clone() },
            connected: true,
        })
        .collect();
    for mouse in &settings.mice {
        if !entries.iter().any(|entry| mouse.matches(&entry.identity)) {
            entries.push(Entry { identity: mouse.identity(), connected: false });
        }
    }
    entries
}

fn title(identity: &MouseIdentity) -> String {
    if identity.name.is_empty() {
        format!("Mouse {:04x}:{:04x}", identity.vendor, identity.product)
    } else {
        identity.name.clone()
    }
}

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    settings: Rc<RefCell<Settings>>,
    connected: Option<&[ipc::Mouse]>,
    save: Save,
) {
    let mice = adw::PreferencesGroup::builder()
        .title("Mice")
        .header_suffix(&super::info::Info::new("Switch a mouse off to leave it as your desktop sets it.").button)
        .build();
    let list = entries(&settings.borrow(), connected.unwrap_or_default());
    if list.is_empty() {
        let text = if connected.is_some() { "No mice found" } else { "Start the background service to see your mice" };
        mice.add(&adw::ActionRow::builder().title(text).build());
    }
    for entry in list {
        mice.add(&mouse_row(entry, &settings, &save));
    }

    let startup = adw::PreferencesGroup::builder().title("Startup").build();
    let login = adw::SwitchRow::builder()
        .title("Start at Login")
        .active(service::starts_at_login())
        .build();
    super::info::add(&login, "Keeps your curve applied after this window closes.");
    login.connect_active_notify(|row| {
        if !service::set_starts_at_login(row.is_active()) {
            row.set_active(service::starts_at_login());
        }
    });
    startup.add(&login);

    let page = adw::PreferencesPage::new();
    page.add(&mice);
    page.add(&startup);
    let dialog = adw::PreferencesDialog::builder().title("Mice & Startup").build();
    dialog.add(&page);
    dialog.present(Some(parent));
}

fn mouse_row(entry: Entry, settings: &Rc<RefCell<Settings>>, save: &Save) -> adw::ExpanderRow {
    let current = settings.borrow().mouse(&entry.identity).cloned();
    let subtitle = format!(
        "{} · {:04x}:{:04x}",
        if entry.connected { "Connected" } else { "Not connected" },
        entry.identity.vendor,
        entry.identity.product
    );
    let row = adw::ExpanderRow::builder()
        .title(glib_escape(&title(&entry.identity)))
        .subtitle(subtitle)
        .show_enable_switch(true)
        .enable_expansion(current.as_ref().is_none_or(|mouse| mouse.enabled))
        .expanded(false)
        .build();
    let timing = current.map(|mouse| mouse.timing).unwrap_or_default();
    let dpi = adw::SpinRow::with_range(0.0, 64_000.0, 50.0);
    dpi.set_title("DPI");
    super::info::add(&dpi, "Lets one curve feel the same on mice with different sensors. 0 if unknown.");
    dpi.set_value(f64::from(timing.dpi));
    let rate = adw::SpinRow::with_range(0.0, 8_000.0, 125.0);
    rate.set_title("Polling Rate");
    super::info::add(&rate, "In Hz. 0 measures it.");
    rate.set_value(f64::from(timing.polling_rate));
    row.add_row(&dpi);
    row.add_row(&rate);

    let identity = Rc::new(entry.identity);
    let edit = {
        let settings = Rc::clone(settings);
        let save = Rc::clone(save);
        move |change: &dyn Fn(&mut mousecurve::config::MouseSettings)| {
            change(settings.borrow_mut().mouse_mut(&identity));
            save();
        }
    };
    let edit = Rc::new(edit);
    let on_toggle = Rc::clone(&edit);
    row.connect_enable_expansion_notify(move |row| {
        let enabled = row.enables_expansion();
        on_toggle(&|mouse| mouse.enabled = enabled);
    });
    let on_dpi = Rc::clone(&edit);
    dpi.connect_value_notify(move |row| {
        let value = row.value() as u32;
        on_dpi(&|mouse| mouse.timing.dpi = value);
    });
    rate.connect_value_notify(move |row| {
        let value = row.value() as u32;
        edit(&|mouse| mouse.timing.polling_rate = value);
    });
    row
}

/// Row titles are markup; mouse names are not.
fn glib_escape(text: &str) -> String {
    gtk::glib::markup_escape_text(text).to_string()
}
