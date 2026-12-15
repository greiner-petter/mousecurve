//! Converts the single settings file of mousecurve 0.1, which held every
//! profile and per-device profile rules, into the current layout.

use super::{MouseSettings, Paths, Settings, profiles, read_small};
use crate::accel::{DeviceTiming, Profile};
use anyhow::Context;
use log::info;
use serde::Deserialize;
use std::fs;

#[derive(Deserialize)]
struct Legacy {
    #[serde(default)]
    profiles: Vec<LegacyProfile>,
    #[serde(default)]
    devices: Vec<LegacyRule>,
}

#[derive(Deserialize)]
struct LegacyProfile {
    name: String,
    #[serde(flatten)]
    profile: Profile,
}

#[derive(Deserialize)]
struct LegacyRule {
    #[serde(rename = "match")]
    matcher: LegacyMatch,
    #[serde(default)]
    config: LegacyDeviceConfig,
}

#[derive(Deserialize)]
struct LegacyMatch {
    vendor: u16,
    product: u16,
    name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct LegacyDeviceConfig {
    disabled: bool,
    #[serde(flatten)]
    timing: DeviceTiming,
}

fn is_legacy(text: &str) -> bool {
    text.parse::<toml::Table>().is_ok_and(|table| table.contains_key("profiles") || table.contains_key("format"))
}

pub fn migrate(paths: &Paths) -> anyhow::Result<()> {
    let Some(text) = read_small(&paths.settings)? else { return Ok(()) };
    if !is_legacy(&text) {
        return Ok(());
    }
    let legacy: Legacy = toml::from_str(&text).context("reading the settings of mousecurve 0.1")?;
    let mut active = None;
    for LegacyProfile { name, mut profile } in legacy.profiles {
        let name = name.replace('/', "-");
        profile.name = profiles::free_name(&paths.profiles, name.trim_start_matches('.'));
        profiles::save(&paths.profiles, &profile)?;
        active.get_or_insert(profile.name);
    }
    let settings = Settings {
        profile: active.unwrap_or_else(|| Settings::default().profile),
        mice: legacy
            .devices
            .into_iter()
            .map(|rule| MouseSettings {
                name: rule.matcher.name.unwrap_or_default(),
                vendor: rule.matcher.vendor,
                product: rule.matcher.product,
                enabled: !rule.config.disabled,
                timing: rule.config.timing,
            })
            .collect(),
    };
    let backup = paths.directory.join("settings-0.1.toml");
    fs::copy(&paths.settings, &backup).with_context(|| format!("keeping a copy at {}", backup.display()))?;
    settings.save(&paths.settings)?;
    info!("converted the settings of mousecurve 0.1, the old file is at {}", backup.display());
    Ok(())
}
