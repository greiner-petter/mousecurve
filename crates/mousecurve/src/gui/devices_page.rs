use super::autostart;
use super::document::{Document, identity_of};
use super::rows::{combo_row, group, icon_button, spin_row, switch_row};
use adw::prelude::*;
use mousecurve_dbus::DeviceInfo;
use mousecurve_profile::{DeviceConfig, DeviceIdentity};
use std::cell::RefCell;
use std::rc::Rc;

type Changed = Rc<dyn Fn()>;

pub struct DevicesPage {
    page: adw::PreferencesPage,
    document: Rc<RefCell<Document>>,
    changed: Changed,
    connected: adw::PreferencesGroup,
    others: adw::PreferencesGroup,
    rows: RefCell<Vec<(adw::PreferencesGroup, gtk::Widget)>>,
    devices: RefCell<Vec<DeviceInfo>>,
}

const FIRST_PROFILE_LABEL: &str = "First profile";

impl DevicesPage {
    pub fn new(document: Rc<RefCell<Document>>, changed: Changed) -> Rc<Self> {
        let page = adw::PreferencesPage::new();
        let engine = group("Engine");
        let autostart_row = switch_row("Accelerate mice", "Turn off to stop the engine, also at future logins");
        autostart_row.set_active(autostart::is_enabled());
        autostart_row.connect_active_notify(|row| {
            if !autostart::set_enabled(row.is_active()) {
                row.set_active(autostart::is_enabled());
            }
        });
        engine.add(&autostart_row);
        page.add(&engine);
        let connected = group("Connected mice");
        connected.set_description(Some("Each mouse can use its own profile and timing"));
        let others = group("Other mice");
        others.set_description(Some("Used by every mouse without settings of its own"));
        page.add(&connected);
        page.add(&others);
        let devices_page = Rc::new(Self {
            page,
            document,
            changed,
            connected,
            others,
            rows: RefCell::new(Vec::new()),
            devices: RefCell::new(Vec::new()),
        });
        devices_page.refresh();
        devices_page
    }

    pub fn widget(&self) -> &adw::PreferencesPage {
        &self.page
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        self.devices.borrow().clone()
    }

    pub fn set_devices(self: &Rc<Self>, devices: Vec<DeviceInfo>) {
        *self.devices.borrow_mut() = devices;
        self.refresh();
    }

    pub fn refresh(self: &Rc<Self>) {
        for (group, row) in self.rows.borrow_mut().drain(..) {
            group.remove(&row);
        }
        let devices = self.devices.borrow().clone();
        if devices.is_empty() {
            let row = adw::ActionRow::builder().title("No mice found").build();
            self.add_row(&self.connected, row.upcast());
        }
        for device in &devices {
            let row = self.device_row(device);
            self.add_row(&self.connected, row.upcast());
        }
        for row in self.timing_rows(None, &self.document.borrow().settings.default_device.clone()) {
            self.add_row(&self.others, row);
        }
    }

    fn add_row(&self, group: &adw::PreferencesGroup, row: gtk::Widget) {
        group.add(&row);
        self.rows.borrow_mut().push((group.clone(), row));
    }

    fn device_row(self: &Rc<Self>, device: &DeviceInfo) -> adw::ExpanderRow {
        let identity = identity_of(device);
        let state = if device.grabbed { "Accelerated" } else { "Untouched" };
        let row = adw::ExpanderRow::builder()
            .title(glib_escape(&device.name))
            .subtitle(format!("{:04x}:{:04x} · {state}", device.vendor, device.product))
            .build();
        let document = self.document.borrow();
        let rule = document.rule(&identity).cloned();
        let config = rule.as_ref().map_or_else(|| document.settings.default_device.clone(), |r| r.config.clone());
        let mut profile_labels = vec![FIRST_PROFILE_LABEL.to_owned()];
        profile_labels.extend(document.profile_names());
        let selected = rule
            .as_ref()
            .and_then(|r| r.profile.as_ref())
            .and_then(|name| document.settings.profiles.iter().position(|p| &p.name == name))
            .map_or(0, |index| index + 1);
        drop(document);

        if rule.is_some() {
            let forget = icon_button("edit-clear-symbolic", "Use the settings for other mice");
            let weak = Rc::downgrade(self);
            let forget_identity = identity.clone();
            forget.connect_clicked(move |_| {
                if let Some(page) = weak.upgrade() {
                    page.document.borrow_mut().forget_rule(&forget_identity);
                    page.refresh();
                    (page.changed)();
                }
            });
            row.add_suffix(&forget);
        }

        let labels: Vec<&str> = profile_labels.iter().map(String::as_str).collect();
        let profile_row = combo_row("Profile", &labels);
        profile_row.set_selected(selected as u32);
        let weak = Rc::downgrade(self);
        let profile_identity = identity.clone();
        profile_row.connect_selected_notify(move |row| {
            if let Some(page) = weak.upgrade() {
                let mut document = page.document.borrow_mut();
                let name = (row.selected() as usize)
                    .checked_sub(1)
                    .and_then(|i| document.settings.profiles.get(i))
                    .map(|p| p.name.clone());
                document.rule_mut(&profile_identity).profile = name;
                drop(document);
                (page.changed)();
            }
        });
        row.add_row(&profile_row);

        let disabled_row = switch_row("Leave untouched", "Pass this mouse through without acceleration");
        disabled_row.set_active(config.disabled);
        let weak = Rc::downgrade(self);
        let disabled_identity = identity.clone();
        disabled_row.connect_active_notify(move |row| {
            if let Some(page) = weak.upgrade() {
                page.document.borrow_mut().rule_mut(&disabled_identity).config.disabled = row.is_active();
                (page.changed)();
            }
        });
        row.add_row(&disabled_row);

        for timing_row in self.timing_rows(Some(&identity), &config) {
            row.add_row(&timing_row);
        }
        row
    }

    fn timing_rows(self: &Rc<Self>, identity: Option<&DeviceIdentity>, config: &DeviceConfig) -> Vec<gtk::Widget> {
        let dpi = spin_row("DPI", "0 uses the curve as it is", 0.0, 100_000.0, 50.0, 0);
        dpi.set_value(f64::from(config.timing.dpi));
        let polling = spin_row("Polling rate", "Reports per second, 0 measures it", 0.0, 8000.0, 125.0, 0);
        polling.set_value(f64::from(config.timing.polling_rate));
        let locked = switch_row("Lock to polling rate", "Assume every report is one polling interval apart");
        locked.set_active(config.timing.lock_to_polling_rate);
        locked.set_sensitive(config.timing.polling_rate > 0);

        let owned_identity = identity.cloned();
        let edit = move |page: &Rc<Self>, change: Box<dyn Fn(&mut DeviceConfig)>| {
            let weak = Rc::downgrade(page);
            let identity = owned_identity.clone();
            move || {
                if let Some(page) = weak.upgrade() {
                    change(page.document.borrow_mut().config_mut(identity.as_ref()));
                    (page.changed)();
                }
            }
        };
        let dpi_value = dpi.clone();
        let on_dpi = edit(self, Box::new(move |config| config.timing.dpi = dpi_value.value() as u32));
        dpi.connect_value_notify(move |_| on_dpi());
        let polling_value = polling.clone();
        let locked_sensitivity = locked.clone();
        let on_polling = edit(
            self,
            Box::new(move |config| {
                config.timing.polling_rate = polling_value.value() as u32;
                locked_sensitivity.set_sensitive(config.timing.polling_rate > 0);
            }),
        );
        polling.connect_value_notify(move |_| on_polling());
        let locked_value = locked.clone();
        let on_locked =
            edit(self, Box::new(move |config| config.timing.lock_to_polling_rate = locked_value.is_active()));
        locked.connect_active_notify(move |_| on_locked());
        vec![dpi.upcast(), polling.upcast(), locked.upcast()]
    }
}

fn glib_escape(text: &str) -> String {
    gtk::glib::markup_escape_text(text).to_string()
}
