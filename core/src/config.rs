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
use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use file::{ProfileFile, SettingsFile};

pub use profiles::Profiles;
pub use validation::validate_profile;

const SETTINGS: &str = "config.toml";
const PROFILES: &str = "profiles";
const STARTER_SETTINGS: &str = "version = 1\nprofile = \"Default\"\n";
const STARTER_PROFILE: &str = "sensitivity = 1.0\n\n[curve]\ntype = \"off\"\n";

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

    pub fn title(&self) -> String {
        if self.name.is_empty() { format!("Mouse {}", self.id()) } else { self.name.clone() }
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

/// Marks an error as the fault of what a settings file says.
#[derive(Debug)]
pub struct BadFile(pub PathBuf);

impl fmt::Display for BadFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} has a problem", self.0.display())
    }
}

pub fn folder() -> anyhow::Result<PathBuf> {
    let config = dirs::config_dir().context("neither XDG_CONFIG_HOME nor HOME is set")?;
    Ok(config.join("mousecurve"))
}

/// Keeps the service from applying settings while a program is halfway through saving them.
#[must_use = "dropping it unlocks the settings"]
pub fn lock(folder: &Path) -> anyhow::Result<File> {
    let lock = || {
        fs::create_dir_all(folder)?;
        let file = File::open(folder)?;
        file.lock()?;
        Ok::<_, io::Error>(file)
    };
    lock().with_context(|| format!("locking {}", folder.display()))
}

fn read(path: &Path) -> anyhow::Result<Option<String>> {
    storage::read(path).with_context(|| BadFile(path.to_owned()))
}

fn load_profiles(folder: &Path) -> anyhow::Result<BTreeMap<String, anyhow::Result<Profile>>> {
    let mut profiles = BTreeMap::new();
    for file in storage::file_names(folder)? {
        let Some(name) = file.strip_suffix(".toml").filter(|name| !name.starts_with('.')) else { continue };
        let path = folder.join(&file);
        let parse = |text: &str| {
            let profile = toml::from_str::<ProfileFile>(text)?.profile()?;
            validate_profile(&profile)?;
            anyhow::Ok(profile)
        };
        let profile = match read(&path) {
            Ok(Some(text)) => parse(&text).context(BadFile(path)),
            Ok(None) => continue,
            Err(error) => Err(error),
        };
        profiles.insert(name.to_owned(), profile);
    }
    Ok(profiles)
}

impl Config {
    pub fn load(folder: &Path) -> anyhow::Result<Self> {
        let profiles = load_profiles(&folder.join(PROFILES))?;
        let path = folder.join(SETTINGS);
        let text = read(&path)?.unwrap_or_default();
        let settings: SettingsFile = toml::from_str(&text).context(BadFile(path.clone()))?;
        let mut working = BTreeMap::new();
        let mut broken = BTreeMap::new();
        for (name, profile) in profiles {
            match profile {
                Ok(profile) => drop(working.insert(name, profile)),
                Err(error) if name == settings.profile_name() => return Err(error),
                Err(error) => drop(broken.insert(name, format!("{:#}", error.root_cause()))),
            }
        }
        settings.config(working, broken).context(BadFile(path))
    }

    /// What each file says, by its path in the settings folder.
    pub fn files(&self) -> anyhow::Result<BTreeMap<PathBuf, String>> {
        let mut files = BTreeMap::from([(SETTINGS.into(), toml::to_string(&SettingsFile::read(self))?)]);
        for (name, profile) in self.profiles.iter() {
            let text = toml::to_string(&ProfileFile::read(profile))?;
            files.insert(Path::new(PROFILES).join(format!("{name}.toml")), text);
        }
        Ok(files)
    }

    /// Touches only what differs from `before`, so profiles that were added by hand in the meantime stay.
    pub fn save(&self, folder: &Path, before: &Self) -> anyhow::Result<()> {
        for (name, profile) in self.profiles.iter() {
            validate_profile(profile).with_context(|| format!("profile \"{name}\""))?;
        }
        let (files, before) = (self.files()?, before.files()?);
        // Backwards, so that config.toml comes last and never names a profile that is not there yet.
        for (path, text) in files.iter().rev() {
            if before.get(path) != Some(text) {
                storage::write(&folder.join(path), text)?;
            }
        }
        for path in before.keys().filter(|path| !files.contains_key(*path)) {
            storage::remove(&folder.join(path))?;
        }
        Ok(())
    }

    /// Leaves something to edit by hand, with the same meaning as no files at all.
    pub fn create_missing(&self, folder: &Path) -> anyhow::Result<()> {
        let profile = folder.join(PROFILES).join(format!("{}.toml", self.profiles.name()));
        for (path, text) in [(profile, STARTER_PROFILE), (folder.join(SETTINGS), STARTER_SETTINGS)] {
            if !path.exists() {
                storage::write(&path, text)?;
            }
        }
        Ok(())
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
            bail!("this looks like a mousecurve profile; put it in the profiles folder next to config.toml instead")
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
