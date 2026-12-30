mod file;
mod profiles;
mod rawaccel;
mod validation;
mod yeetmouse;

use crate::accel::Profile;
use crate::storage;
use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;
use std::path::{Path, PathBuf};

pub use profiles::Profiles;
pub use validation::validate_profile;

#[derive(Clone, Debug, PartialEq, SmartDefault)]
pub struct Config {
    #[default(true)]
    pub active: bool,
    pub profiles: Profiles,
    pub mice: Vec<MouseSettings>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseIdentity {
    pub name: String,
    pub vendor: u16,
    pub product: u16,
}

#[derive(Clone, Debug, PartialEq, SmartDefault)]
pub struct MouseSettings {
    pub identity: MouseIdentity,
    #[default(true)]
    pub enabled: bool,
    /// 0 if unknown.
    pub dpi: u32,
    /// 0 if unknown.
    pub polling_rate: u32,
}

impl MouseIdentity {
    pub fn id(&self) -> String {
        format!("{:04x}:{:04x}", self.vendor, self.product)
    }

    /// The kernel program knows a mouse only by its vendor and product; the name is for people.
    pub fn same_model(&self, other: &Self) -> bool {
        (self.vendor, self.product) == (other.vendor, other.product)
    }
}

impl MouseSettings {
    pub fn matches(&self, identity: &MouseIdentity) -> bool {
        self.identity.same_model(identity)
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

pub struct ImportSummary {
    /// By the names they got here; the first is in use.
    pub profiles: Vec<String>,
    pub left_out: Vec<String>,
}

struct Imported {
    profiles: Vec<(String, Profile)>,
    mice: Vec<MouseSettings>,
    left_out: Vec<String>,
}

pub fn path() -> anyhow::Result<PathBuf> {
    let config = dirs::config_dir().context("neither XDG_CONFIG_HOME nor HOME is set")?;
    Ok(config.join("mousecurve").join("config.toml"))
}

impl Config {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let config = toml::from_str::<file::File>(text)?.config()?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> anyhow::Result<()> {
        self.profiles
            .iter()
            .try_for_each(|(name, profile)| validate_profile(profile).with_context(|| format!("profiles.{name}")))
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let Some(text) = storage::read(path)? else { return Ok(Self::default()) };
        Self::parse(&text).with_context(|| format!("{} has a problem", path.display()))
    }

    pub fn text(&self) -> anyhow::Result<String> {
        Ok(toml::to_string(&file::File::read(self))?)
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        self.validate()?;
        storage::write(path, &self.text()?)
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

    pub fn import(&mut self, text: &str) -> anyhow::Result<ImportSummary> {
        let mut imported = if text.trim_start().starts_with('{') {
            rawaccel::import(text)?
        } else if text.lines().any(|line| line.trim_start().starts_with('[')) {
            bail!("this looks like a file from mousecurve, which `import` does not read")
        } else {
            yeetmouse::import(text)?
        };
        let profiles: Vec<String> =
            imported.profiles.into_iter().map(|(name, profile)| self.profiles.import(&name, profile)).collect();
        if let Some(first) = profiles.first() {
            self.profiles.select(first)?;
        }
        for mouse in imported.mice {
            match self.mouse(&mouse.identity) {
                None => self.mice.push(mouse),
                Some(own) if *own != mouse => {
                    imported
                        .left_out
                        .push(format!("the settings of {}, which already has its own", mouse.identity.name));
                }
                Some(_) => {}
            }
        }
        Ok(ImportSummary { profiles, left_out: imported.left_out })
    }
}
