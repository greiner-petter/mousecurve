use crate::commands::status::{State, details};
use crate::connection::Connection;
use clap::ValueEnum;
use mousecurve_core::ipc::{Message, Status};
use std::io::{self, Write};
use std::thread::sleep;
use std::time::Duration;

const RECONNECT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    Text,
    Json,
    Waybar,
}

fn line(format: Format, status: Option<&Status>) -> anyhow::Result<String> {
    let state = State::of(status);
    Ok(match format {
        Format::Text => state.to_string(),
        Format::Json => serde_json::to_string(&serde_json::json!({ "state": state.to_string(), "status": status }))?,
        Format::Waybar => {
            let mut tooltip = vec![format!("mousecurve: {state}")];
            tooltip.extend(status.map(details).unwrap_or_default());
            serde_json::to_string(&serde_json::json!({
                "text": state.to_string(),
                "alt": state.to_string(),
                "class": state.to_string(),
                "tooltip": tooltip.join("\n"),
            }))?
        }
    })
}

pub fn run(format: Format) -> anyhow::Result<()> {
    let mut stdout = io::stdout();
    let mut last = String::new();
    let mut emit = |status: Option<&Status>| -> anyhow::Result<()> {
        let next = line(format, status)?;
        if next != last {
            writeln!(stdout, "{next}")?;
            last = next;
        }
        Ok(())
    };
    loop {
        if let Ok(mut connection) = Connection::open() {
            while let Ok(Some(message)) = connection.next() {
                if let Message::Status(status) = message {
                    emit(Some(&status))?;
                }
            }
        }
        emit(None)?;
        sleep(RECONNECT);
    }
}
