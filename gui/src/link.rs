use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use mousecurve_core::ipc::{self, Message, Request};
use std::time::Duration;

const RETRY: Duration = Duration::from_millis(500);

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
    let path = ipc::socket_path()?;
    let address = gio::UnixSocketAddress::new(&path);
    let connection = gio::SocketClient::new().connect_future(&address).await?;
    connection
        .output_stream()
        .write_all_future(Request::Speed.to_line(), glib::Priority::DEFAULT)
        .await
        .map_err(|(_, error)| error)?;
    let input = gio::DataInputStream::new(&connection.input_stream());
    while let Some(line) = input.read_line_utf8_future(glib::Priority::DEFAULT).await? {
        match Message::from_line(&line) {
            Ok(message) => on_message(Some(message)),
            Err(error) => log::warn!("the engine sent something unexpected: {error}"),
        }
    }
    Ok(())
}
