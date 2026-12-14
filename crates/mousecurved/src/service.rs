use crate::input::InputHandle;
use mousecurve_dbus::{API_VERSION, DeviceInfo};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use zbus::interface;
use zbus::message::Header;
use zbus::names::{OwnedUniqueName, UniqueName};
use zbus::object_server::SignalEmitter;

pub struct Engine {
    input: InputHandle,
    active: AtomicBool,
    watchers: Mutex<HashSet<OwnedUniqueName>>,
}

impl Engine {
    pub fn new(input: InputHandle) -> Self {
        Self { input, active: AtomicBool::new(true), watchers: Mutex::new(HashSet::new()) }
    }

    pub fn input(&self) -> &InputHandle {
        &self.input
    }

    fn watchers_lock(&self) -> MutexGuard<'_, HashSet<OwnedUniqueName>> {
        self.watchers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn watchers(&self) -> Vec<OwnedUniqueName> {
        self.watchers_lock().iter().cloned().collect()
    }

    pub fn forget_watcher(&self, name: &UniqueName<'_>) {
        let mut watchers = self.watchers_lock();
        watchers.retain(|watcher| watcher.as_str() != name.as_str());
        self.input.speed_wanted.store(!watchers.is_empty(), Ordering::Relaxed);
    }

    pub fn set_active(&self, active: bool) -> bool {
        let changed = self.active.swap(active, Ordering::Relaxed) != active;
        if changed {
            self.input.set_active(active);
        }
        changed
    }
}

#[interface(name = "net.greinerpetter.mousecurve.Engine")]
impl Engine {
    fn list_devices(&self) -> Vec<DeviceInfo> {
        self.input.devices.borrow().clone()
    }

    fn watch_speed(&self, #[zbus(header)] header: Header<'_>) {
        if let Some(sender) = header.sender() {
            self.watchers_lock().insert(sender.to_owned().into());
            self.input.speed_wanted.store(true, Ordering::Relaxed);
        }
    }

    fn unwatch_speed(&self, #[zbus(header)] header: Header<'_>) {
        if let Some(sender) = header.sender() {
            self.forget_watcher(sender);
        }
    }

    #[zbus(signal)]
    pub async fn speed_sample(
        emitter: &SignalEmitter<'_>,
        device: &str,
        input_speed: f64,
        output_speed: f64,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn devices_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(property)]
    fn settings_problem(&self) -> String {
        self.input.settings_problem.borrow().clone()
    }

    #[zbus(property)]
    fn active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn api_version(&self) -> u32 {
        API_VERSION
    }
}
