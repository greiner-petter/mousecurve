use anyhow::Context;
use mousecurve_dbus::EngineProxy;

pub async fn connect() -> anyhow::Result<EngineProxy<'static>> {
    let connection = zbus::Connection::session().await.context("connecting to the session bus")?;
    EngineProxy::new(&connection).await.context("reaching the mousecurve engine")
}
