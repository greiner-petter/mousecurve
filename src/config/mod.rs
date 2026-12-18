//! The one file the window writes and the engine follows:
//! `~/.config/mousecurve/config.toml`, with the curve and the settings of
//! each mouse.

pub mod rawaccel;

use crate::accel::{DeviceTiming, Profile, validate_profile, validate_timing};
use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Applies to every mouse.
    pub curve: Profile,
    #[serde(rename = "mouse", skip_serializing_if = "Vec::is_empty")]
    pub mice: Vec<MouseSettings>,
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

fn absolute_variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute())
}

/// Where the file lives.
pub fn path() -> anyhow::Result<PathBuf> {
    let config = absolute_variable("XDG_CONFIG_HOME")
        .or_else(|| absolute_variable("HOME").map(|home| home.join(".config")))
        .context("neither XDG_CONFIG_HOME nor HOME is set")?;
    Ok(config.join("mousecurve").join("config.toml"))
}

/// The curve's problems, in one line.
pub fn check_curve(curve: &Profile) -> anyhow::Result<()> {
    validate_profile(curve)
        .map_err(|errors| anyhow!(errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")))
}

impl Config {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let config: Config = toml::from_str(text)?;
        check_curve(&config.curve).context("the curve")?;
        for mouse in &config.mice {
            validate_timing(&mouse.timing).map_err(|errors| {
                anyhow!("{}: {}", mouse.name, errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
            })?;
        }
        Ok(config)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Reads the file, or the defaults when there is none yet.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        match read_small(path).with_context(|| format!("reading {}", path.display()))? {
            Some(text) => Self::parse(&text).with_context(|| format!("{} has a problem", path.display())),
            None => Ok(Self::default()),
        }
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        check_curve(&self.curve)?;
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

    /// Takes the curve from a Raw Accel settings file, and its settings for
    /// mice that have none yet. Returns the name of the curve.
    pub fn import_rawaccel(&mut self, json: &str) -> anyhow::Result<String> {
        let imported = rawaccel::import(json)?;
        let (name, curve) = imported.profiles.into_iter().next().context("the file has no curve in it")?;
        self.curve = curve;
        for mouse in imported.mice {
            if self.mouse(&mouse.identity()).is_none() {
                self.mice.push(mouse);
            }
        }
        Ok(name)
    }
}

fn read_small(path: &Path) -> io::Result<Option<String>> {
    match fs::File::open(path) {
        Ok(file) => {
            if file.metadata()?.len() > MAX_FILE_BYTES {
                return Err(io::Error::other(format!("larger than {MAX_FILE_BYTES} bytes")));
            }
            io::read_to_string(file).map(Some)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Replaces the file in one step, so the engine never reads half of it.
fn write_atomic(path: &Path, text: &str) -> anyhow::Result<()> {
    let write = || -> io::Result<()> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".new");
        let temporary = PathBuf::from(temporary);
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    };
    write().with_context(|| format!("writing {}", path.display()))
}
