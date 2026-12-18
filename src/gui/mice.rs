//! The Mice & Startup dialog: settings that belong to this computer and stay
//! the same whatever the curve.

use super::controls::{self, SliderRow, Spec, SwitchRow};
use super::info::Info;
use super::service;
use crate::config::{Config, MouseIdentity, MouseSettings};
use crate::ipc;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Save = Rc<dyn Fn()>;

struct Entry {
    identity: MouseIdentity,
    connected: bool,
}

/// Connected mice first, then mice that have settings but are not plugged in.
fn entries(settings: &Config, connected: &[ipc::Mouse]) -> Vec<Entry> {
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

/// A page of the dialog: a header bar with the title (and a back button on
/// pages below the first) over a column with the sidebar's spacing.
fn page(title: &str, column: &gtk::Box) -> adw::NavigationPage {
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(column)
        .build();
    let toolbar = adw::ToolbarView::builder().content(&scrolled).build();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    adw::NavigationPage::builder().title(title).child(&toolbar).build()
}

/// 20px between sections, 10px within, as in the sidebar.
fn column() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(20)
        .margin_top(12)
        .margin_bottom(20)
        .margin_start(20)
        .margin_end(20)
        .build()
}

/// A heading, with an (i) when `info` is set, above what follows it.
fn section(title: &str, info: &str) -> gtk::Box {
    let section = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(controls::GAP).build();
    let heading = gtk::Box::builder().spacing(6).build();
    heading.append(&controls::section_title(title));
    if !info.is_empty() {
        heading.append(&Info::new(info).button);
    }
    section.append(&heading);
    section
}

/// Startup first, then a switch for each mouse. A mouse's row opens its page
/// with its DPI and polling rate.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    settings: Rc<RefCell<Config>>,
    connected: Option<&[ipc::Mouse]>,
    save: Save,
) {
    let navigation = adw::NavigationView::new();
    let main = column();

    let startup = section("Startup", "");
    let login = SwitchRow::new("Start at Login", "Keeps your curve applied after this window closes.", false);
    login.set_resettable(false);
    login.set_active(service::starts_at_login());
    let shown = Rc::downgrade(&login);
    login.connect_changed(move |active| {
        if !service::set_starts_at_login(active)
            && let Some(login) = shown.upgrade()
        {
            login.set_active(service::starts_at_login());
        }
    });
    let card = controls::boxed_list();
    card.append(&login.row);
    startup.append(&card);
    main.append(&startup);

    let mice = section("Mice", "Switch a mouse off to leave it as your desktop sets it.");
    let card = controls::boxed_list();
    let list = entries(&settings.borrow(), connected.unwrap_or_default());
    if list.is_empty() {
        let text = if connected.is_some() { "No mice found" } else { "Start the background service to see your mice" };
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .wrap(true)
            .margin_top(controls::GAP)
            .margin_bottom(controls::GAP)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["dim-label"])
            .build();
        card.append(&gtk::ListBoxRow::builder().activatable(false).selectable(false).child(&label).build());
    }
    let pages: Vec<adw::NavigationPage> = list.into_iter().map(|entry| mouse(entry, &settings, &save, &card)).collect();
    let pushes = navigation.clone();
    card.connect_row_activated(move |_, row| {
        if let Some(page) = pages.get(row.index() as usize) {
            pushes.push(page);
        }
    });
    mice.append(&card);
    main.append(&mice);

    navigation.add(&page("Mice & Startup", &main));
    let dialog = adw::Dialog::builder().title("Mice & Startup").content_width(480).child(&navigation).build();
    // The row's handlers last as long as the dialog.
    dialog.connect_closed(move |_| {
        let _ = &login;
    });
    dialog.present(Some(parent));
}

/// Adds a mouse's row, with its switch, to `card`, and returns the page its
/// row opens: its DPI and polling rate.
fn mouse(entry: Entry, settings: &Rc<RefCell<Config>>, save: &Save, card: &gtk::ListBox) -> adw::NavigationPage {
    let current = settings.borrow().mouse(&entry.identity).cloned();
    let name = title(&entry.identity);
    let subtitle = format!(
        "{} · {:04x}:{:04x}",
        if entry.connected { "Connected" } else { "Not connected" },
        entry.identity.vendor,
        entry.identity.product
    );
    let switch = gtk::Switch::builder()
        .active(current.as_ref().is_none_or(|mouse| mouse.enabled))
        .valign(gtk::Align::Center)
        .tooltip_text("Accelerate")
        .build();
    let suffix = gtk::Box::builder().spacing(12).build();
    suffix.append(&switch);
    suffix.append(&gtk::Image::builder().icon_name("go-next-symbolic").pixel_size(12).css_classes(["chevron"]).build());
    let (row, _) = controls::header_row(&name, &subtitle, &suffix);
    row.set_activatable(true);
    card.append(&row);

    let timing = current.map(|mouse| mouse.timing).unwrap_or_default();
    let dpi = SliderRow::new(
        Spec::new(
            "DPI",
            "Lets one curve feel the same on mice with different sensors. 0 if unknown.",
            (0.0, 64_000.0),
            (0.0, 64_000.0),
        )
        .digits(0),
        0.0,
    );
    dpi.hide_slider();
    dpi.set_value(f64::from(timing.dpi));
    let rate = SliderRow::new(
        Spec::new("Polling Rate", "How often the mouse reports. 0 measures it.", (0.0, 8_000.0), (0.0, 8_000.0))
            .digits(0)
            .unit(" Hz"),
        0.0,
    );
    rate.hide_slider();
    rate.set_value(f64::from(timing.polling_rate));
    let rows = controls::boxed_list();
    rows.append(&dpi.row);
    rows.append(&rate.row);
    let overrides = section("Overrides", "");
    overrides.append(&rows);
    let content = column();
    content.append(&overrides);

    let identity = Rc::new(entry.identity);
    let edit = {
        let settings = Rc::clone(settings);
        let save = Rc::clone(save);
        Rc::new(move |change: &dyn Fn(&mut MouseSettings)| {
            change(settings.borrow_mut().mouse_mut(&identity));
            save();
        })
    };
    let on_toggle = Rc::clone(&edit);
    switch.connect_active_notify(move |switch| {
        let enabled = switch.is_active();
        on_toggle(&|mouse| mouse.enabled = enabled);
    });
    let on_dpi = Rc::clone(&edit);
    dpi.connect_changed(move |value| on_dpi(&|mouse| mouse.timing.dpi = value as u32));
    rate.connect_changed(move |value| edit(&|mouse| mouse.timing.polling_rate = value as u32));
    // The rows' handlers last as long as the page.
    let page = page(&name, &content);
    page.connect_destroy(move |_| {
        let _ = (&dpi, &rate);
    });
    page
}
