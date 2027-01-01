use super::controls::{NumberRow, Spec};
use super::info;
use adw::prelude::*;
use mousecurve_core::config::{Config, MouseIdentity, MouseSettings};
use mousecurve_core::status::{MouseState, MouseStatus, Status};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const DPI: Spec = Spec::new(
    "DPI",
    "Lets one curve feel the same on mice with different sensors; 0 if unknown.",
    (0.0, 100_000.0),
    100.0,
    0,
);
const POLLING_RATE: Spec = Spec::new("Polling Rate", "Reports per second; 0 measures it.", (0.0, 8_000.0), 125.0, 0);

struct Row {
    identity: MouseIdentity,
    row: adw::ExpanderRow,
    warning: gtk::Image,
    enabled: gtk::Switch,
    dpi: NumberRow,
    polling_rate: NumberRow,
}

pub struct Mice {
    pub group: adw::PreferencesGroup,
    config: Rc<RefCell<Config>>,
    changed: Rc<dyn Fn()>,
    refreshing: Cell<bool>,
    rows: RefCell<Vec<Row>>,
}

/// The mice that are here, then those that only have settings. Mice of one model share one entry.
fn entries(config: &Config, status: &Status) -> Vec<(MouseIdentity, Option<MouseStatus>)> {
    let mut entries: Vec<(MouseIdentity, Option<MouseStatus>)> = Vec::new();
    for mouse in &status.mice {
        match entries.iter_mut().find(|(identity, _)| identity.same_model(&mouse.mouse.identity)) {
            Some((_, entry)) if mouse.state == MouseState::Failed => *entry = Some(mouse.clone()),
            Some(_) => {}
            None => entries.push((mouse.mouse.identity.clone(), Some(mouse.clone()))),
        }
    }
    for mouse in &config.mice {
        if !entries.iter().any(|(identity, _)| mouse.matches(identity)) {
            entries.push((mouse.identity.clone(), None));
        }
    }
    entries
}

fn describe(mouse: Option<&MouseStatus>, status: &Status) -> String {
    let Some(mouse) = mouse else { return "Not connected".to_owned() };
    match mouse.state {
        MouseState::Failed => format!("Not working: {}", mouse.mouse.problem.as_deref().unwrap_or("unknown reason")),
        _ if status.active.is_none() => "Connected".to_owned(),
        MouseState::Accelerated => "Accelerated".to_owned(),
        MouseState::PassedThrough => "Acceleration is off".to_owned(),
        MouseState::Disabled => "Left as your desktop sets it".to_owned(),
    }
}

impl Mice {
    pub fn new(config: Rc<RefCell<Config>>, changed: Rc<dyn Fn()>) -> Rc<Self> {
        Rc::new(Self {
            group: adw::PreferencesGroup::builder()
                .title("Mice")
                .header_suffix(&info::button("Switch a mouse off to leave it as your desktop sets it."))
                .build(),
            config,
            changed,
            refreshing: Cell::new(false),
            rows: RefCell::default(),
        })
    }

    fn edit(&self, identity: &MouseIdentity, change: impl FnOnce(&mut MouseSettings)) {
        if !self.refreshing.get() {
            change(self.config.borrow_mut().mouse_mut(identity));
            (self.changed)();
        }
    }

    fn row(self: &Rc<Self>, identity: MouseIdentity) -> Row {
        let title = if identity.name.is_empty() { format!("Mouse {}", identity.id()) } else { identity.name.clone() };
        let row = adw::ExpanderRow::builder().use_markup(false).title(title).tooltip_text(identity.id()).build();
        let warning = gtk::Image::builder().icon_name("dialog-warning-symbolic").css_classes(["warning"]).build();
        row.add_prefix(&warning);
        let enabled = gtk::Switch::builder().valign(gtk::Align::Center).tooltip_text("Accelerate This Mouse").build();
        row.add_suffix(&enabled);
        let (dpi, polling_rate) = (NumberRow::new(DPI, 0.0), NumberRow::new(POLLING_RATE, 0.0));
        row.add_row(&dpi.row);
        row.add_row(&polling_rate.row);

        let model = identity.clone();
        enabled.connect_active_notify(weak!(self, |mice, switch| {
            mice.edit(&model, |mouse| mouse.enabled = switch.is_active());
        }));
        let model = identity.clone();
        dpi.connect_changed(weak!(self, |mice, dpi| {
            mice.edit(&model, |mouse| mouse.dpi = dpi as u32);
        }));
        let model = identity.clone();
        polling_rate.connect_changed(weak!(self, |mice, rate| {
            mice.edit(&model, |mouse| mouse.polling_rate = rate as u32);
        }));
        Row { identity, row, warning, enabled, dpi, polling_rate }
    }

    pub fn show(self: &Rc<Self>, status: &Status) {
        let entries = entries(&self.config.borrow(), status);
        self.group.set_description(entries.is_empty().then_some("No mouse is connected"));
        self.refreshing.set(true);
        let mut rows = self.rows.borrow_mut();
        if !rows.iter().map(|row| &row.identity).eq(entries.iter().map(|(identity, _)| identity)) {
            let mut before = std::mem::take(&mut *rows);
            for row in &before {
                self.group.remove(&row.row);
            }
            for (identity, _) in &entries {
                let row = match before.iter().position(|row| row.identity == *identity) {
                    Some(index) => before.swap_remove(index),
                    None => self.row(identity.clone()),
                };
                self.group.add(&row.row);
                rows.push(row);
            }
        }
        for (row, (identity, mouse)) in rows.iter().zip(&entries) {
            let settings = self.config.borrow().mouse(identity).cloned().unwrap_or_default();
            let failed = mouse.as_ref().is_some_and(|mouse| mouse.state == MouseState::Failed);
            row.row.set_subtitle(&describe(mouse.as_ref(), status));
            row.warning.set_visible(failed && settings.enabled);
            row.enabled.set_active(settings.enabled);
            row.dpi.show(f64::from(settings.dpi));
            row.polling_rate.show(f64::from(settings.polling_rate));
        }
        self.refreshing.set(false);
    }
}
