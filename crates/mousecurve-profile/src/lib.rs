mod device;
mod error;
mod file;
pub mod rawaccel;
mod settings;

pub use device::{DeviceConfig, DeviceIdentity, DeviceMatch, DeviceRule};
pub use error::SettingsError;
pub use file::{DIRECTORY_NAME, FILE_NAME, FileError, settings_directory, settings_path};
pub use settings::{FORMAT_VERSION, MAX_DEVICE_RULES, MAX_DOCUMENT_BYTES, MAX_PROFILES, Resolved, Settings};
