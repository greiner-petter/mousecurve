use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;
use zbus::{DBusError, proxy};

pub const SERVICE: &str = "net.greinerpetter.mousecurve";
pub const OBJECT_PATH: &str = "/net/greinerpetter/mousecurve";
pub const INTERFACE: &str = "net.greinerpetter.mousecurve.Engine";
pub const ACTION_CONFIGURE: &str = "net.greinerpetter.mousecurve.configure";
pub const ACTION_MANAGE_DEFAULTS: &str = "net.greinerpetter.mousecurve.manage-defaults";
pub const API_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DeviceInfo {
    pub id: String,
    pub vendor: u16,
    pub product: u16,
    pub name: String,
    pub grabbed: bool,
    pub virtual_node: String,
}

#[derive(Debug, DBusError)]
#[zbus(prefix = "net.greinerpetter.mousecurve.Error")]
pub enum EngineError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotAuthorized(String),
    InvalidSettings(String),
    VersionConflict(String),
    Storage(String),
}

#[proxy(
    interface = "net.greinerpetter.mousecurve.Engine",
    default_service = "net.greinerpetter.mousecurve",
    default_path = "/net/greinerpetter/mousecurve"
)]
pub trait Engine {
    fn list_devices(&self) -> Result<Vec<DeviceInfo>, EngineError>;

    fn get_settings(&self) -> Result<(u64, String), EngineError>;

    fn set_settings(&self, expected_version: u64, document: &str) -> Result<u64, EngineError>;

    fn get_default_settings(&self) -> Result<(u64, String), EngineError>;

    fn set_default_settings(&self, expected_version: u64, document: &str) -> Result<u64, EngineError>;

    fn watch_speed(&self) -> Result<(), EngineError>;

    fn unwatch_speed(&self) -> Result<(), EngineError>;

    #[zbus(signal)]
    fn speed_sample(&self, device: &str, input_speed: f64, output_speed: f64) -> zbus::Result<()>;

    #[zbus(signal)]
    fn settings_changed(&self, uid: u32, version: u64) -> zbus::Result<()>;

    #[zbus(signal)]
    fn devices_changed(&self) -> zbus::Result<()>;

    #[zbus(property)]
    fn active_user(&self) -> zbus::Result<u32>;

    #[zbus(property)]
    fn api_version(&self) -> zbus::Result<u32>;
}
