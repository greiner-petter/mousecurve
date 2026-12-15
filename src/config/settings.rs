use super::{read_small, write_atomic};
use crate::accel::{DeviceTiming, validate_timing};
use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Settings that belong to this computer rather than to a profile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The active profile, applied to every mouse.
    pub profile: String,
    #[serde(rename = "mouse", skip_serializing_if = "Vec::is_empty")]
    pub mice: Vec<MouseSettings>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { profile: "Default".into(), mice: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MouseIdentity {
    pub vendor: u16,
    pub product: u16,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseSettings {
    /// The mouse's name. Empty matches any mouse with this vendor and product.
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    pub enabled: bool,
    #[serde(flatten)]
    pub timing: DeviceTiming,
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self { name: String::new(), vendor: 0, product: 0, enabled: true, timing: DeviceTiming::default() }
    }
}

impl MouseSettings {
    pub fn for_mouse(identity: &MouseIdentity) -> Self {
        Self { name: identity.name.clone(), vendor: identity.vendor, product: identity.product, ..Self::default() }
    }

    pub fn matches(&self, identity: &MouseIdentity) -> bool {
        self.vendor == identity.vendor
            && self.product == identity.product
            && (self.name.is_empty() || self.name == identity.name)
    }

    pub fn identity(&self) -> MouseIdentity {
        MouseIdentity { vendor: self.vendor, product: self.product, name: self.name.clone() }
    }
}

impl Settings {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let settings: Settings = toml::from_str(text)?;
        for mouse in &settings.mice {
            validate_timing(&mouse.timing).map_err(|errors| {
                anyhow!("{}: {}", mouse.name, errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
            })?;
        }
        Ok(settings)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    /// Reads the settings, or the defaults when the file does not exist yet.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = read_small(path).with_context(|| format!("reading {}", path.display()))?;
        match text {
            Some(text) => Self::parse(&text).with_context(|| format!("{} has a problem", path.display())),
            None => Ok(Self::default()),
        }
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        write_atomic(path, &self.to_toml())
    }

    pub fn mouse(&self, identity: &MouseIdentity) -> Option<&MouseSettings> {
        self.mice.iter().find(|mouse| mouse.matches(identity))
    }

    /// The settings for `identity`, added with defaults if it has none yet.
    pub fn mouse_mut(&mut self, identity: &MouseIdentity) -> &mut MouseSettings {
        let index = match self.mice.iter().position(|mouse| mouse.matches(identity)) {
            Some(index) => index,
            None => {
                self.mice.push(MouseSettings::for_mouse(identity));
                self.mice.len() - 1
            }
        };
        &mut self.mice[index]
    }
}
