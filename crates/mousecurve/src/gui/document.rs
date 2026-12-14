use mousecurve_core::{Axis, Profile};
use mousecurve_dbus::DeviceInfo;
use mousecurve_profile::{DeviceConfig, DeviceIdentity, DeviceMatch, DeviceRule, Settings};

pub struct Document {
    pub version: u64,
    pub saved: Settings,
    pub settings: Settings,
    pub profile: usize,
    pub axis: Axis,
}

pub fn identity_of(device: &DeviceInfo) -> DeviceIdentity {
    DeviceIdentity { vendor: device.vendor, product: device.product, name: device.name.clone() }
}

impl Document {
    pub fn new(version: u64, settings: Settings) -> Self {
        Self { version, saved: settings.clone(), settings, profile: 0, axis: Axis::X }
    }

    pub fn load(&mut self, version: u64, settings: Settings) {
        self.version = version;
        self.saved = settings.clone();
        self.settings = settings;
        self.profile = self.profile.min(self.settings.profiles.len().saturating_sub(1));
    }

    pub fn is_dirty(&self) -> bool {
        self.settings != self.saved
    }

    pub fn revert(&mut self) {
        self.settings = self.saved.clone();
        self.profile = self.profile.min(self.settings.profiles.len().saturating_sub(1));
    }

    pub fn profile(&self) -> &Profile {
        &self.settings.profiles[self.profile]
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        &mut self.settings.profiles[self.profile]
    }

    pub fn editing_axis(&self) -> Axis {
        if self.profile().speed.whole { Axis::X } else { self.axis }
    }

    pub fn profile_names(&self) -> Vec<String> {
        self.settings.profiles.iter().map(|profile| profile.name.clone()).collect()
    }

    pub fn add_profile(&mut self) {
        let mut profile = self.profile().clone();
        profile.name = (1..)
            .map(|n| format!("Profile {n}"))
            .find(|name| self.settings.profile(name).is_none())
            .unwrap_or_default();
        self.settings.profiles.push(profile);
        self.profile = self.settings.profiles.len() - 1;
    }

    pub fn remove_profile(&mut self) -> bool {
        if self.settings.profiles.len() < 2 {
            return false;
        }
        let removed = self.settings.profiles.remove(self.profile);
        for rule in &mut self.settings.devices {
            if rule.profile.as_deref() == Some(removed.name.as_str()) {
                rule.profile = None;
            }
        }
        self.profile = self.profile.min(self.settings.profiles.len() - 1);
        true
    }

    pub fn rename_profile(&mut self, name: &str) -> bool {
        let name = name.trim();
        let taken = self.settings.profiles.iter().enumerate().any(|(i, p)| i != self.profile && p.name == name);
        if name.is_empty() || taken {
            return false;
        }
        let old = std::mem::replace(&mut self.profile_mut().name, name.to_owned());
        for rule in &mut self.settings.devices {
            if rule.profile.as_deref() == Some(old.as_str()) {
                rule.profile = Some(name.to_owned());
            }
        }
        true
    }

    pub fn set_separate_axes(&mut self, separate: bool) {
        let profile = self.profile_mut();
        if separate && profile.accel_y == Default::default() {
            profile.accel_y = profile.accel_x.clone();
        }
        profile.speed.whole = !separate;
    }

    pub fn rule(&self, identity: &DeviceIdentity) -> Option<&DeviceRule> {
        self.settings.rule_for(identity)
    }

    pub fn rule_mut(&mut self, identity: &DeviceIdentity) -> &mut DeviceRule {
        let position = self.settings.devices.iter().position(|rule| rule.matcher.matches(identity));
        let index = position.unwrap_or_else(|| {
            self.settings.devices.push(DeviceRule {
                label: identity.name.clone(),
                matcher: DeviceMatch::exact(identity),
                profile: None,
                config: self.settings.default_device.clone(),
            });
            self.settings.devices.len() - 1
        });
        &mut self.settings.devices[index]
    }

    pub fn forget_rule(&mut self, identity: &DeviceIdentity) {
        self.settings.devices.retain(|rule| !rule.matcher.matches(identity));
    }

    pub fn config_mut(&mut self, identity: Option<&DeviceIdentity>) -> &mut DeviceConfig {
        match identity {
            Some(identity) => &mut self.rule_mut(identity).config,
            None => &mut self.settings.default_device,
        }
    }
}
