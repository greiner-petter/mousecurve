use serde::{Deserialize, Serialize};
use zbus::proxy;
use zbus::zvariant::Type;

/// The engine's bus name. It must differ from the GUI's application ID,
/// which GTK claims as a bus name of its own to keep a single window.
pub const SERVICE: &str = "net.greinerpetter.mousecurve.Engine";
pub const OBJECT_PATH: &str = "/net/greinerpetter/mousecurve";
pub const INTERFACE: &str = "net.greinerpetter.mousecurve.Engine";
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

#[proxy(
    interface = "net.greinerpetter.mousecurve.Engine",
    default_service = "net.greinerpetter.mousecurve.Engine",
    default_path = "/net/greinerpetter/mousecurve"
)]
pub trait Engine {
    fn list_devices(&self) -> zbus::Result<Vec<DeviceInfo>>;

    fn watch_speed(&self) -> zbus::Result<()>;

    fn unwatch_speed(&self) -> zbus::Result<()>;

    #[zbus(signal)]
    fn speed_sample(&self, device: &str, input_speed: f64, output_speed: f64) -> zbus::Result<()>;

    #[zbus(signal)]
    fn devices_changed(&self) -> zbus::Result<()>;

    #[zbus(property)]
    fn settings_problem(&self) -> zbus::Result<String>;

    #[zbus(property)]
    fn active(&self) -> zbus::Result<bool>;

    #[zbus(property)]
    fn api_version(&self) -> zbus::Result<u32>;
}
