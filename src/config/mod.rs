//! The files the window writes and the engine follows.
//!
//! ```text
//! ~/.config/mousecurve/
//!     settings.toml        which profile is active, per-mouse settings
//!     profiles/
//!         Default.toml     one curve per file, named after the file
//!         Gaming.toml
//! ```

pub mod profiles;
pub mod rawaccel;
mod settings;

pub use settings::{MouseIdentity, MouseSettings, Settings};

use crate::accel::Profile;
use anyhow::{Context, bail};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 1 << 20;

/// Where the configuration lives.
#[derive(Clone, Debug)]
pub struct Paths {
    pub directory: PathBuf,
    pub settings: PathBuf,
    pub profiles: PathBuf,
}

fn absolute_variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute())
}

impl Paths {
    pub fn locate() -> anyhow::Result<Self> {
        let config = absolute_variable("XDG_CONFIG_HOME")
            .or_else(|| absolute_variable("HOME").map(|home| home.join(".config")))
            .context("neither XDG_CONFIG_HOME nor HOME is set")?;
        Ok(Self::at(config.join("mousecurve")))
    }

    pub fn at(directory: PathBuf) -> Self {
        Self { settings: directory.join("settings.toml"), profiles: directory.join("profiles"), directory }
    }

    pub fn profile(&self, name: &str) -> PathBuf {
        profiles::path(&self.profiles, name)
    }
}

/// Makes sure there is a profile to use: creates the Default profile on
/// first run.
pub fn prepare(paths: &Paths) -> anyhow::Result<()> {
    fs::create_dir_all(&paths.profiles).with_context(|| format!("creating {}", paths.profiles.display()))?;
    if profiles::list(&paths.profiles)?.is_empty() {
        let profile = Profile::default();
        profiles::save(&paths.profiles, &profile)?;
        let mut settings = Settings::load(&paths.settings)?;
        settings.profile = profile.name;
        settings.save(&paths.settings)?;
    }
    Ok(())
}

/// Reads the settings and the profile they make active.
pub fn load_active(paths: &Paths) -> anyhow::Result<(Settings, Profile)> {
    let settings = Settings::load(&paths.settings)?;
    let profile = profiles::load(&paths.profiles, &settings.profile)?;
    Ok((settings, profile))
}

/// Makes `name` the active profile.
pub fn activate(paths: &Paths, name: &str) -> anyhow::Result<()> {
    if !paths.profile(name).exists() {
        bail!("there is no profile named \"{name}\"");
    }
    let mut settings = Settings::load(&paths.settings)?;
    if settings.profile != name {
        settings.profile = name.to_owned();
        settings.save(&paths.settings)?;
    }
    Ok(())
}

/// Adds the file's profiles under names that are still free, and its mouse
/// settings for mice that have none yet. Returns the new profile names.
pub fn import_rawaccel(paths: &Paths, json: &str) -> anyhow::Result<Vec<String>> {
    let imported = rawaccel::import(json)?;
    let mut names = Vec::new();
    for mut profile in imported.profiles {
        profile.name = profiles::free_name(&paths.profiles, &profile.name);
        profiles::save(&paths.profiles, &profile)?;
        names.push(profile.name);
    }
    let mut settings = Settings::load(&paths.settings)?;
    for mouse in imported.mice {
        if settings.mouse(&mouse.identity()).is_none() {
            settings.mice.push(mouse);
        }
    }
    settings.save(&paths.settings)?;
    Ok(names)
}

pub(crate) fn read_small(path: &Path) -> io::Result<Option<String>> {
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
pub(crate) fn write_atomic(path: &Path, text: &str) -> anyhow::Result<()> {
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
