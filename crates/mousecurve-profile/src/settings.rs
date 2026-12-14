use crate::{DeviceConfig, DeviceIdentity, DeviceRule, SettingsError};
use mousecurve_core::{Profile, validate_profile, validate_timing};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const FORMAT_VERSION: u32 = 1;
pub const MAX_DOCUMENT_BYTES: usize = 1 << 20;
pub const MAX_PROFILES: usize = 64;
pub const MAX_DEVICE_RULES: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub format: u32,
    pub default_device: DeviceConfig,
    pub profiles: Vec<Profile>,
    pub devices: Vec<DeviceRule>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            format: FORMAT_VERSION,
            default_device: DeviceConfig::default(),
            profiles: vec![Profile::default()],
            devices: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Resolved<'a> {
    pub profile: &'a Profile,
    pub config: &'a DeviceConfig,
}

impl Settings {
    pub fn parse(document: &str) -> Result<Self, SettingsError> {
        if document.len() > MAX_DOCUMENT_BYTES {
            return Err(SettingsError::TooLarge(MAX_DOCUMENT_BYTES));
        }
        let settings: Settings = toml::from_str(document).map_err(|e| SettingsError::Syntax(e.to_string()))?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.format > FORMAT_VERSION {
            return Err(SettingsError::UnsupportedFormat(self.format));
        }
        if self.profiles.is_empty() {
            return Err(SettingsError::NoProfiles);
        }
        if self.profiles.len() > MAX_PROFILES {
            return Err(SettingsError::TooManyProfiles(MAX_PROFILES));
        }
        if self.devices.len() > MAX_DEVICE_RULES {
            return Err(SettingsError::TooManyDeviceRules(MAX_DEVICE_RULES));
        }
        let mut names = HashSet::new();
        for profile in &self.profiles {
            if !names.insert(profile.name.as_str()) {
                return Err(SettingsError::DuplicateProfile(profile.name.clone()));
            }
            validate_profile(profile)
                .map_err(|errors| SettingsError::InvalidProfile { profile: profile.name.clone(), errors })?;
        }
        validate_timing(&self.default_device.timing)
            .map_err(|errors| SettingsError::InvalidDevice { device: "default".into(), errors })?;
        for rule in &self.devices {
            if let Some(profile) = &rule.profile
                && !names.contains(profile.as_str())
            {
                return Err(SettingsError::UnknownProfile { rule: rule.label.clone(), profile: profile.clone() });
            }
            validate_timing(&rule.config.timing)
                .map_err(|errors| SettingsError::InvalidDevice { device: rule.label.clone(), errors })?;
        }
        Ok(())
    }

    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.name == name)
    }

    pub fn rule_for(&self, device: &DeviceIdentity) -> Option<&DeviceRule> {
        self.devices.iter().find(|rule| rule.matcher.matches(device))
    }

    pub fn resolve(&self, device: &DeviceIdentity) -> Option<Resolved<'_>> {
        let rule = self.rule_for(device);
        let profile = rule
            .and_then(|r| r.profile.as_deref())
            .and_then(|name| self.profile(name))
            .or_else(|| self.profiles.first())?;
        let config = rule.map_or(&self.default_device, |r| &r.config);
        Some(Resolved { profile, config })
    }
}
