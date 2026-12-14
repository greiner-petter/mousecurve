use zbus::OwnedObjectPath;
use zbus::proxy;

#[proxy(
    interface = "org.freedesktop.login1.Seat",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1/seat/seat0"
)]
pub trait Seat {
    #[zbus(property)]
    fn active_session(&self) -> zbus::Result<(String, OwnedObjectPath)>;
}

#[proxy(interface = "org.freedesktop.login1.Session", default_service = "org.freedesktop.login1")]
pub trait Session {
    #[zbus(property)]
    fn user(&self) -> zbus::Result<(u32, OwnedObjectPath)>;

    #[zbus(property)]
    fn class(&self) -> zbus::Result<String>;
}

const USER_CLASSES: [&str; 2] = ["user", "user-early"];

pub async fn user_of_session(connection: &zbus::Connection, session: OwnedObjectPath) -> Option<u32> {
    if session.as_str() == "/" {
        return None;
    }
    let proxy = SessionProxy::builder(connection).path(session).build().await.ok()?;
    let class = proxy.class().await.ok()?;
    if !USER_CLASSES.contains(&class.as_str()) {
        return None;
    }
    proxy.user().await.ok().map(|(uid, _)| uid)
}

pub async fn active_user(seat: &SeatProxy<'_>) -> Option<u32> {
    let (_, session) = seat.active_session().await.ok()?;
    user_of_session(seat.inner().connection(), session).await
}
