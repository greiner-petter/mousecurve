use super::runtime::on_runtime;
use gtk::gio;
use gtk::prelude::*;
use mousecurve_dbus::DeviceInfo;

const GNOME_MOUSE_SCHEMA: &str = "org.gnome.desktop.peripherals.mouse";
const GNOME_PROFILE_KEY: &str = "accel-profile";
const FLAT: &str = "flat";
const KWIN_SERVICE: &str = "org.kde.KWin";
const KWIN_DEVICE_PATH: &str = "/org/kde/KWin/InputDevice";
const KWIN_DEVICE_INTERFACE: &str = "org.kde.KWin.InputDevice";
const KWIN_FLAT_PROPERTY: &str = "pointerAccelerationProfileFlat";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Plasma,
    Unknown,
}

pub fn detect() -> Desktop {
    let current = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_uppercase();
    if current.split(':').any(|name| name == "GNOME") {
        Desktop::Gnome
    } else if current.split(':').any(|name| name == "KDE") {
        Desktop::Plasma
    } else {
        Desktop::Unknown
    }
}

fn gnome_settings() -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(GNOME_MOUSE_SCHEMA, true)?;
    Some(gio::Settings::new(GNOME_MOUSE_SCHEMA))
}

fn kwin_nodes(devices: &[DeviceInfo]) -> Vec<String> {
    devices.iter().filter(|d| d.grabbed && !d.virtual_node.is_empty()).map(|d| d.virtual_node.clone()).collect()
}

async fn kwin_device(connection: &zbus::Connection, node: &str) -> zbus::Result<zbus::Proxy<'static>> {
    zbus::Proxy::new(connection, KWIN_SERVICE, format!("{KWIN_DEVICE_PATH}/{node}"), KWIN_DEVICE_INTERFACE).await
}

pub async fn accelerates(desktop: Desktop, devices: &[DeviceInfo]) -> bool {
    match desktop {
        Desktop::Gnome => gnome_settings().is_some_and(|settings| settings.string(GNOME_PROFILE_KEY) != FLAT),
        Desktop::Plasma => {
            let nodes = kwin_nodes(devices);
            on_runtime(async move {
                let connection = zbus::Connection::session().await?;
                for node in nodes {
                    let device = kwin_device(&connection, &node).await?;
                    if !device.get_property::<bool>(KWIN_FLAT_PROPERTY).await? {
                        return Ok(true);
                    }
                }
                Ok(false)
            })
            .await
            .unwrap_or(false)
        }
        Desktop::Unknown => false,
    }
}

pub async fn make_flat(desktop: Desktop, devices: &[DeviceInfo]) -> anyhow::Result<()> {
    match desktop {
        Desktop::Gnome => {
            if let Some(settings) = gnome_settings() {
                settings.set_string(GNOME_PROFILE_KEY, FLAT)?;
            }
            Ok(())
        }
        Desktop::Plasma => {
            let nodes = kwin_nodes(devices);
            on_runtime(async move {
                let connection = zbus::Connection::session().await?;
                for node in nodes {
                    kwin_device(&connection, &node).await?.set_property(KWIN_FLAT_PROPERTY, true).await?;
                }
                Ok(())
            })
            .await
        }
        Desktop::Unknown => Ok(()),
    }
}
