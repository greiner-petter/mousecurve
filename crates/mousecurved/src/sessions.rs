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
}

pub async fn active_user(seat: &SeatProxy<'_>) -> Option<u32> {
    let (_, session) = seat.active_session().await.ok()?;
    if session.as_str() == "/" {
        return None;
    }
    let proxy = SessionProxy::builder(seat.inner().connection()).path(session).build().await.ok()?;
    proxy.user().await.ok().map(|(uid, _)| uid)
}
