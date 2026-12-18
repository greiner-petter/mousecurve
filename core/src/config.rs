mod rawaccel;
#[cfg(test)]
mod tests {
    mod config;
    mod rawaccel;
    mod yeetmouse;
}
mod yeetmouse;

use crate::accel::{DeviceTiming, Profile, validate_profile, validate_timing};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[default(true)]
    pub active: bool,
    pub curve: Profile,
    #[serde(rename = "mouse", skip_serializing_if = "Vec::is_empty")]
    pub mice: Vec<MouseSettings>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseIdentity {
    pub name: String,
    pub vendor: u16,
    pub product: u16,
}

#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseSettings {
    #[serde(flatten)]
    pub identity: MouseIdentity,
    #[default(true)]
    pub enabled: bool,
    #[serde(flatten)]
    pub timing: DeviceTiming,
}

impl MouseSettings {
    pub fn matches(&self, identity: &MouseIdentity) -> bool {
        self.identity.vendor == identity.vendor
            && self.identity.product == identity.product
            && (self.identity.name.is_empty() || self.identity.name == identity.name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    RawAccel,
    YeetMouse,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::RawAccel => "Raw Accel",
            Source::YeetMouse => "YeetMouse",
        }
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Source::RawAccel => "settings.json",
            Source::YeetMouse => "yeetmouse.conf",
        }
    }
}

pub(crate) struct Imported {
    pub name: String,
    pub curve: Profile,
    pub mice: Vec<MouseSettings>,
}

pub fn path() -> anyhow::Result<PathBuf> {
    let config = dirs::config_dir().context("neither XDG_CONFIG_HOME nor HOME is set")?;
    Ok(config.join("mousecurve").join("config.toml"))
}

impl Config {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let config: Config = toml::from_str(text)?;
        validate_profile(&config.curve).context("the curve")?;
        for mouse in &config.mice {
            let MouseIdentity { vendor, product, .. } = mouse.identity;
            validate_timing(&mouse.timing).with_context(|| format!("mouse {vendor:04x}:{product:04x}"))?;
        }
        Ok(config)
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
        };
        Self::parse(&text).with_context(|| format!("{} has a problem", path.display()))
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        validate_profile(&self.curve)?;
        let text = toml::to_string(self)?;
        let directory = path.parent().context("the config file has no folder")?;
        let write = || -> io::Result<()> {
            fs::create_dir_all(directory)?;
            let mut file = NamedTempFile::new_in(directory)?;
            file.write_all(text.as_bytes())?;
            file.as_file().sync_all()?;
            file.persist(path)?;
            Ok(())
        };
        write().with_context(|| format!("writing {}", path.display()))
    }

    pub fn mouse(&self, identity: &MouseIdentity) -> Option<&MouseSettings> {
        self.mice.iter().find(|mouse| mouse.matches(identity))
    }

    pub fn mouse_mut(&mut self, identity: &MouseIdentity) -> &mut MouseSettings {
        let index = self.mice.iter().position(|mouse| mouse.matches(identity)).unwrap_or_else(|| {
            self.mice.push(MouseSettings { identity: identity.clone(), ..MouseSettings::default() });
            self.mice.len() - 1
        });
        &mut self.mice[index]
    }

    pub fn import(&mut self, source: Source, text: &str) -> anyhow::Result<String> {
        let imported = match source {
            Source::RawAccel => rawaccel::import(text)?,
            Source::YeetMouse => yeetmouse::import(text)?,
        };
        self.curve = imported.curve;
        for mouse in imported.mice {
            if self.mouse(&mouse.identity).is_none() {
                self.mice.push(mouse);
            }
        }
        Ok(imported.name)
    }
}
