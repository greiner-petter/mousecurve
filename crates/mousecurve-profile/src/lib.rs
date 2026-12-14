mod device;
mod error;
pub mod rawaccel;
mod settings;

pub use device::{DeviceConfig, DeviceIdentity, DeviceMatch, DeviceRule};
pub use error::SettingsError;
pub use settings::{FORMAT_VERSION, MAX_DEVICE_RULES, MAX_DOCUMENT_BYTES, MAX_PROFILES, Resolved, Settings};
