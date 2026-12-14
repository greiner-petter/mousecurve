//! Config file: ~/.config/mousecurve/config.toml (the daemon reloads it on change).

use crate::accel::Profile;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub profile: Profile,
    /// Only grab mice whose name contains one of these (empty = all mice).
    pub devices: Vec<String>,
}

pub fn path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("mousecurve").join("config.toml")
}

pub fn load() -> Result<Config> {
    let p = path();
    match std::fs::read_to_string(&p) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("reading {}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
    }
}

pub fn save(c: &Config) -> Result<()> {
    let p = path();
    std::fs::create_dir_all(p.parent().unwrap())?;
    let text = format!(
        "# mousecurve config. Speeds are in counts/ms (inches/s at 1000 DPI).\n# Edit here or with `mousecurve gui`; the daemon reloads this file on save.\n\n{}",
        toml::to_string_pretty(c)?
    );
    // write atomically so the daemon never reads a half-written file
    let tmp = p.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}
