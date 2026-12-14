mod authorization;
mod input;
mod service;
mod sessions;
mod store;

use anyhow::Context;
use futures_util::StreamExt;
use input::InputHandle;
use log::{info, warn};
use mousecurve_dbus::{OBJECT_PATH, SERVICE};
use service::{Engine, State};
use sessions::SeatProxy;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::{Owner, SettingsStore};
use zbus::fdo::DBusProxy;
use zbus::names::BusName;
use zbus::object_server::SignalEmitter;

const STATE_DIRECTORY_VARIABLE: &str = "STATE_DIRECTORY";
const FALLBACK_STATE_DIRECTORY: &str = "/var/lib/mousecurve";
const SPEED_SAMPLE_INTERVAL: Duration = Duration::from_micros(16_667);

fn state_directory() -> PathBuf {
    std::env::var_os(STATE_DIRECTORY_VARIABLE)
        .and_then(|value| std::env::split_paths(&value).next())
        .unwrap_or_else(|| PathBuf::from(FALLBACK_STATE_DIRECTORY))
}

async fn current_owner(seat: &SeatProxy<'_>) -> Owner {
    sessions::active_user(seat).await.map_or(Owner::LoginScreen, Owner::User)
}

async fn follow_sessions(connection: zbus::Connection, state: Arc<State>) -> anyhow::Result<()> {
    let seat = SeatProxy::new(&connection).await?;
    let mut changes = seat.receive_active_session_changed().await;
    let engine = connection.object_server().interface::<_, Engine>(OBJECT_PATH).await?;
    loop {
        let owner = current_owner(&seat).await;
        if state.switch_owner(owner) {
            info!("now following {owner:?}");
            engine.get().await.active_user_changed(engine.signal_emitter()).await?;
        }
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}

async fn forward_speed(connection: zbus::Connection, state: Arc<State>) -> anyhow::Result<()> {
    let mut speed = state.input.speed.clone();
    while speed.changed().await.is_ok() {
        let Some(sample) = speed.borrow_and_update().clone() else { continue };
        for watcher in state.watchers() {
            let emitter =
                SignalEmitter::new(&connection, OBJECT_PATH)?.set_destination(BusName::Unique(watcher.into()));
            if let Err(error) =
                Engine::speed_sample(&emitter, &sample.device, sample.input_speed, sample.output_speed).await
            {
                warn!("could not send a speed sample: {error}");
            }
        }
        tokio::time::sleep(SPEED_SAMPLE_INTERVAL).await;
    }
    Ok(())
}

async fn forward_devices(connection: zbus::Connection, state: Arc<State>) -> anyhow::Result<()> {
    let mut devices = state.input.devices.clone();
    let emitter = SignalEmitter::new(&connection, OBJECT_PATH)?;
    while devices.changed().await.is_ok() {
        devices.borrow_and_update();
        Engine::devices_changed(&emitter).await?;
    }
    Ok(())
}

async fn forget_departed_watchers(connection: zbus::Connection, state: Arc<State>) -> anyhow::Result<()> {
    let bus = DBusProxy::new(&connection).await?;
    let mut departures = bus.receive_name_owner_changed().await?;
    while let Some(signal) = departures.next().await {
        let Ok(args) = signal.args() else { continue };
        if let (BusName::Unique(name), None) = (args.name(), args.new_owner().as_ref()) {
            state.forget_watcher(name);
        }
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let store = SettingsStore::open(&state_directory()).context("opening the settings directory")?;
    let initial = store.load(Owner::LoginScreen).settings;
    let input = InputHandle::spawn(initial).context("starting the input loop")?;
    let state = Arc::new(State {
        store: Mutex::new(store),
        input,
        owner: Mutex::new(Owner::LoginScreen),
        watchers: Mutex::new(HashSet::new()),
    });
    let connection = zbus::connection::Builder::system()
        .serve_at(OBJECT_PATH, Engine { state: Arc::clone(&state) })
        .name(SERVICE)
        .build()
        .await
        .context("connecting to the system bus")?;
    info!("serving {SERVICE}");
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        result = follow_sessions(connection.clone(), Arc::clone(&state)) => result?,
        result = forward_speed(connection.clone(), Arc::clone(&state)) => result?,
        result = forward_devices(connection.clone(), Arc::clone(&state)) => result?,
        result = forget_departed_watchers(connection.clone(), Arc::clone(&state)) => result?,
        _ = terminate.recv() => info!("stopping"),
        _ = tokio::signal::ctrl_c() => info!("stopping"),
    }
    Ok(())
}
