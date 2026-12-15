//! Desktops accelerate the pointer too. Stacked on top of a curve that
//! makes the curve hard to predict, so the window offers to turn it off.

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use mousecurve::ipc;
use std::time::Duration;

const GNOME_MOUSE_SCHEMA: &str = "org.gnome.desktop.peripherals.mouse";
const GNOME_PROFILE_KEY: &str = "accel-profile";
const FLAT: &str = "flat";
const KWIN_SERVICE: &str = "org.kde.KWin";
const KWIN_DEVICE_PATH: &str = "/org/kde/KWin/InputDevice";
const KWIN_DEVICE_INTERFACE: &str = "org.kde.KWin.InputDevice";
const KWIN_FLAT_PROPERTY: &str = "pointerAccelerationProfileFlat";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Plasma,
    Unknown,
}

impl Desktop {
    pub fn detect() -> Self {
        let current = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_uppercase();
        if current.split(':').any(|name| name == "GNOME") {
            Desktop::Gnome
        } else if current.split(':').any(|name| name == "KDE") {
            Desktop::Plasma
        } else {
            Desktop::Unknown
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Desktop::Gnome => "GNOME",
            Desktop::Plasma => "Plasma",
            Desktop::Unknown => "Your desktop",
        }
    }

    /// Whether the desktop accelerates the mice the engine took over.
    pub fn accelerates(self, mice: &[ipc::Mouse]) -> bool {
        match self {
            Desktop::Gnome => gnome_settings().is_some_and(|settings| settings.string(GNOME_PROFILE_KEY) != FLAT),
            Desktop::Plasma => {
                let Some(bus) = session_bus() else { return false };
                virtual_nodes(mice).any(|node| {
                    kwin_property(&bus, node, KWIN_FLAT_PROPERTY).and_then(|v| v.get::<bool>()) == Some(false)
                })
            }
            Desktop::Unknown => false,
        }
    }

    pub fn make_flat(self, mice: &[ipc::Mouse]) -> anyhow::Result<()> {
        match self {
            Desktop::Gnome => {
                if let Some(settings) = gnome_settings() {
                    settings.set_string(GNOME_PROFILE_KEY, FLAT)?;
                }
                Ok(())
            }
            Desktop::Plasma => {
                let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
                for node in virtual_nodes(mice) {
                    let arguments = (KWIN_DEVICE_INTERFACE, KWIN_FLAT_PROPERTY, true.to_variant()).to_variant();
                    call(&bus, node, "Set", &arguments)?;
                }
                Ok(())
            }
            Desktop::Unknown => Ok(()),
        }
    }
}

fn gnome_settings() -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(GNOME_MOUSE_SCHEMA, true)?;
    Some(gio::Settings::new(GNOME_MOUSE_SCHEMA))
}

fn session_bus() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()
}

fn virtual_nodes(mice: &[ipc::Mouse]) -> impl Iterator<Item = &str> {
    mice.iter().filter(|m| m.accelerated && !m.virtual_node.is_empty()).map(|m| m.virtual_node.as_str())
}

fn call(
    bus: &gio::DBusConnection,
    node: &str,
    method: &str,
    arguments: &glib::Variant,
) -> Result<glib::Variant, glib::Error> {
    bus.call_sync(
        Some(KWIN_SERVICE),
        &format!("{KWIN_DEVICE_PATH}/{node}"),
        PROPERTIES_INTERFACE,
        method,
        Some(arguments),
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT.as_millis() as i32,
        gio::Cancellable::NONE,
    )
}

fn kwin_property(bus: &gio::DBusConnection, node: &str, property: &str) -> Option<glib::Variant> {
    let reply = call(bus, node, "Get", &(KWIN_DEVICE_INTERFACE, property).to_variant()).ok()?;
    reply.child_value(0).as_variant()
}
