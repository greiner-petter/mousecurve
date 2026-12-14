use crate::authorization::{authorize, caller_uid};
use crate::input::InputHandle;
use crate::store::{Owner, SaveError, SettingsStore};
use mousecurve_dbus::{ACTION_CONFIGURE, ACTION_MANAGE_DEFAULTS, API_VERSION, DeviceInfo, EngineError};
use mousecurve_profile::Settings;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use zbus::interface;
use zbus::message::Header;
use zbus::names::{OwnedUniqueName, UniqueName};
use zbus::object_server::SignalEmitter;

pub const NO_USER: u32 = u32::MAX;

pub struct State {
    pub store: Mutex<SettingsStore>,
    pub input: InputHandle,
    pub owner: Mutex<Owner>,
    pub watchers: Mutex<HashSet<OwnedUniqueName>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl State {
    pub fn owner(&self) -> Owner {
        *lock(&self.owner)
    }

    pub fn switch_owner(&self, owner: Owner) -> bool {
        let mut current = lock(&self.owner);
        if *current == owner {
            return false;
        }
        *current = owner;
        lock(&self.watchers).clear();
        self.input.speed_wanted.store(false, Ordering::Relaxed);
        let settings = lock(&self.store).load(owner).settings;
        self.input.apply(settings);
        true
    }

    pub fn watchers(&self) -> Vec<OwnedUniqueName> {
        lock(&self.watchers).iter().cloned().collect()
    }

    pub fn forget_watcher(&self, name: &UniqueName<'_>) {
        let mut watchers = lock(&self.watchers);
        watchers.retain(|watcher| watcher.as_str() != name.as_str());
        self.input.speed_wanted.store(!watchers.is_empty(), Ordering::Relaxed);
    }

    fn read(&self, owner: Owner) -> (u64, String) {
        let stored = lock(&self.store).load(owner);
        (stored.version, stored.settings.to_toml())
    }

    fn write(&self, owner: Owner, expected_version: u64, document: &str) -> Result<u64, EngineError> {
        let settings = Settings::parse(document).map_err(|e| EngineError::InvalidSettings(e.to_string()))?;
        let version = match lock(&self.store).save(owner, expected_version, settings.clone()) {
            Ok(version) => version,
            Err(SaveError::Conflict { current }) => {
                return Err(EngineError::VersionConflict(format!(
                    "settings changed elsewhere, now at version {current}"
                )));
            }
            Err(SaveError::Io(error)) => return Err(EngineError::Storage(error.to_string())),
        };
        if self.owner() == owner {
            self.input.apply(settings);
        }
        Ok(version)
    }
}

pub struct Engine {
    pub state: Arc<State>,
}

fn owner_uid(owner: Owner) -> u32 {
    match owner {
        Owner::User(uid) => uid,
        Owner::LoginScreen => NO_USER,
    }
}

#[interface(name = "net.greinerpetter.mousecurve.Engine")]
impl Engine {
    fn list_devices(&self) -> Vec<DeviceInfo> {
        self.state.input.devices.borrow().clone()
    }

    async fn get_settings(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(u64, String), EngineError> {
        let uid = caller_uid(connection, &header).await?;
        Ok(self.state.read(Owner::User(uid)))
    }

    async fn set_settings(
        &self,
        expected_version: u64,
        document: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<u64, EngineError> {
        let uid = caller_uid(connection, &header).await?;
        authorize(connection, &header, ACTION_CONFIGURE).await?;
        let version = self.state.write(Owner::User(uid), expected_version, document)?;
        Self::settings_changed(&emitter, uid, version).await?;
        Ok(version)
    }

    fn get_default_settings(&self) -> (u64, String) {
        self.state.read(Owner::LoginScreen)
    }

    async fn set_default_settings(
        &self,
        expected_version: u64,
        document: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<u64, EngineError> {
        authorize(connection, &header, ACTION_MANAGE_DEFAULTS).await?;
        let version = self.state.write(Owner::LoginScreen, expected_version, document)?;
        Self::settings_changed(&emitter, NO_USER, version).await?;
        Ok(version)
    }

    async fn watch_speed(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), EngineError> {
        let uid = caller_uid(connection, &header).await?;
        if self.state.owner() != Owner::User(uid) {
            return Err(EngineError::NotAuthorized("only the active user can watch the mouse".into()));
        }
        let sender = header.sender().ok_or_else(|| EngineError::NotAuthorized("unknown caller".into()))?;
        lock(&self.state.watchers).insert(sender.to_owned().into());
        self.state.input.speed_wanted.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn unwatch_speed(&self, #[zbus(header)] header: Header<'_>) {
        if let Some(sender) = header.sender() {
            self.state.forget_watcher(sender);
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
    pub async fn settings_changed(emitter: &SignalEmitter<'_>, uid: u32, version: u64) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn devices_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(property)]
    fn active_user(&self) -> u32 {
        owner_uid(self.state.owner())
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn api_version(&self) -> u32 {
        API_VERSION
    }
}
