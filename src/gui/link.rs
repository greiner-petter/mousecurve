//! Listens to the engine. Reconnects on its own when the engine restarts.

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use mousecurve::ipc::{self, Message};
use std::time::Duration;

const RETRY: Duration = Duration::from_millis(500);

/// Calls `on_message` with every message from the engine, and with `None`
/// whenever the engine can not be reached.
pub fn follow(on_message: impl Fn(Option<Message>) + 'static) {
    glib::spawn_future_local(async move {
        loop {
            if let Err(error) = listen(&on_message).await {
                log::debug!("engine connection: {error}");
            }
            on_message(None);
            glib::timeout_future(RETRY).await;
        }
    });
}

async fn listen(on_message: &impl Fn(Option<Message>)) -> anyhow::Result<()> {
    let path = ipc::socket_path().ok_or_else(|| anyhow::anyhow!("XDG_RUNTIME_DIR is not set"))?;
    let address = gio::UnixSocketAddress::new(&path);
    let connection = gio::SocketClient::new().connect_future(&address).await?;
    let input = gio::DataInputStream::new(&connection.input_stream());
    while let Some(line) = input.read_line_utf8_future(glib::Priority::DEFAULT).await? {
        match serde_json::from_str::<Message>(&line) {
            Ok(message) => on_message(Some(message)),
            Err(error) => log::warn!("the engine sent something unexpected: {error}"),
        }
    }
    Ok(())
}
