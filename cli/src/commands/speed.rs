use crate::connection::Connection;
use anyhow::bail;
use mousecurve_core::ipc::{Message, Request};
use std::io::{self, Write};

pub fn run() -> anyhow::Result<()> {
    let mut connection = Connection::open()?;
    connection.send(Request::Speed)?;
    let mut stdout = io::stdout();
    loop {
        match connection.next()? {
            Some(Message::Speed(speed)) => writeln!(stdout, "{speed:.2}")?,
            Some(_) => {}
            None => bail!("the engine stopped"),
        }
    }
}
