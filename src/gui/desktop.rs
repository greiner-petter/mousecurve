use gtk::gio;
use gtk::prelude::*;
use std::path::Path;

const GNOME_MOUSE_SCHEMA: &str = "org.gnome.desktop.peripherals.mouse";
const GNOME_PROFILE_KEY: &str = "accel-profile";
const FLAT: &str = "flat";
const KERNEL_DRIVERS: [(&str, &str); 3] =
    [("yeetmouse", "YeetMouse"), ("leetmouse", "LeetMouse"), ("maccel", "maccel")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Unknown,
}

impl Desktop {
    pub fn detect() -> Self {
        let current = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        if current.split(':').any(|name| name.eq_ignore_ascii_case("GNOME")) {
            Desktop::Gnome
        } else {
            Desktop::Unknown
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Desktop::Gnome => "GNOME",
            Desktop::Unknown => "Your desktop",
        }
    }

    pub fn accelerates(self) -> bool {
        match self {
            Desktop::Gnome => gnome_settings().is_some_and(|settings| settings.string(GNOME_PROFILE_KEY) != FLAT),
            Desktop::Unknown => false,
        }
    }

    pub fn make_flat(self) -> anyhow::Result<()> {
        if let Desktop::Gnome = self
            && let Some(settings) = gnome_settings()
        {
            settings.set_string(GNOME_PROFILE_KEY, FLAT)?;
        }
        Ok(())
    }
}

pub fn kernel_driver() -> Option<&'static str> {
    KERNEL_DRIVERS.iter().find(|(module, _)| Path::new("/sys/module").join(module).exists()).map(|&(_, name)| name)
}

fn gnome_settings() -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(GNOME_MOUSE_SCHEMA, true)?;
    Some(gio::Settings::new(GNOME_MOUSE_SCHEMA))
}
