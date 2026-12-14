use mousecurve_core::DeviceTiming;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceConfig {
    pub disabled: bool,
    #[serde(flatten)]
    pub timing: DeviceTiming,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceIdentity {
    pub vendor: u16,
    pub product: u16,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceMatch {
    pub vendor: u16,
    pub product: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl DeviceMatch {
    pub fn exact(identity: &DeviceIdentity) -> Self {
        Self { vendor: identity.vendor, product: identity.product, name: Some(identity.name.clone()) }
    }

    pub fn matches(&self, identity: &DeviceIdentity) -> bool {
        self.vendor == identity.vendor
            && self.product == identity.product
            && self.name.as_ref().is_none_or(|name| *name == identity.name)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceRule {
    pub label: String,
    #[serde(rename = "match")]
    pub matcher: DeviceMatch,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    pub config: DeviceConfig,
}
