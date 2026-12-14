mod input;
mod service;
mod sessions;

use anyhow::Context;
use futures_util::StreamExt;
use input::InputHandle;
use log::{info, warn};
use mousecurve_dbus::{OBJECT_PATH, SERVICE};
use mousecurve_profile::settings_path;
use service::Engine;
use sessions::SeatProxy;
use std::time::Duration;
use zbus::fdo::DBusProxy;
use zbus::names::BusName;
use zbus::object_server::{InterfaceRef, SignalEmitter};

const SPEED_SAMPLE_INTERVAL: Duration = Duration::from_micros(16_667);

async fn engine(connection: &zbus::Connection) -> zbus::Result<InterfaceRef<Engine>> {
    connection.object_server().interface::<_, Engine>(OBJECT_PATH).await
}

async fn follow_seat(connection: zbus::Connection) -> anyhow::Result<()> {
    let engine = engine(&connection).await?;
    let system = match zbus::Connection::system().await {
        Ok(system) => system,
        Err(error) => {
            warn!("cannot reach logind, staying active: {error}");
            return std::future::pending().await;
        }
    };
    let seat = SeatProxy::new(&system).await?;
    let mut changes = seat.receive_active_session_changed().await;
    let uid = unsafe { libc::getuid() };
    loop {
        let active = sessions::active_user(&seat).await.is_none_or(|user| user == uid);
        if engine.get().await.set_active(active) {
            engine.get().await.active_changed(engine.signal_emitter()).await?;
        }
        if changes.next().await.is_none() {
            return std::future::pending().await;
        }
    }
}

async fn forward_speed(connection: zbus::Connection) -> anyhow::Result<()> {
    let engine = engine(&connection).await?;
    let mut speed = engine.get().await.input().speed.clone();
    while speed.changed().await.is_ok() {
        let Some(sample) = speed.borrow_and_update().clone() else { continue };
        for watcher in engine.get().await.watchers() {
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

async fn forward_devices(connection: zbus::Connection) -> anyhow::Result<()> {
    let engine = engine(&connection).await?;
    let mut devices = engine.get().await.input().devices.clone();
    while devices.changed().await.is_ok() {
        devices.borrow_and_update();
        Engine::devices_changed(engine.signal_emitter()).await?;
    }
    Ok(())
}

async fn forward_settings_problem(connection: zbus::Connection) -> anyhow::Result<()> {
    let engine = engine(&connection).await?;
    let mut problem = engine.get().await.input().settings_problem.clone();
    while problem.changed().await.is_ok() {
        problem.borrow_and_update();
        engine.get().await.settings_problem_changed(engine.signal_emitter()).await?;
    }
    Ok(())
}

async fn forget_departed_watchers(connection: zbus::Connection) -> anyhow::Result<()> {
    let engine = engine(&connection).await?;
    let bus = DBusProxy::new(&connection).await?;
    let mut departures = bus.receive_name_owner_changed().await?;
    while let Some(signal) = departures.next().await {
        let Ok(args) = signal.args() else { continue };
        if let (BusName::Unique(name), None) = (args.name(), args.new_owner().as_ref()) {
            engine.get().await.forget_watcher(name);
        }
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let path = settings_path()?;
    info!("reading settings from {}", path.display());
    let input = InputHandle::spawn(path).context("starting the input loop")?;
    let connection = zbus::connection::Builder::session()
        .serve_at(OBJECT_PATH, Engine::new(input))
        .name(SERVICE)
        .build()
        .await
        .context("connecting to the session bus, or another mousecurved is already running")?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        result = follow_seat(connection.clone()) => result?,
        result = forward_speed(connection.clone()) => result?,
        result = forward_devices(connection.clone()) => result?,
        result = forward_settings_problem(connection.clone()) => result?,
        result = forget_departed_watchers(connection.clone()) => result?,
        _ = terminate.recv() => info!("stopping"),
        _ = tokio::signal::ctrl_c() => info!("stopping"),
    }
    Ok(())
}
