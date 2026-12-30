use crate::commands::status;
use clap::ValueEnum;
use mousecurve_core::status::Status;
use std::io::{self, Write};
use std::thread::sleep;
use std::time::Duration;

const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    Text,
    Json,
    Waybar,
}

fn line(format: Format, status: &Status) -> anyhow::Result<String> {
    let state = status.state.to_string();
    Ok(match format {
        Format::Text => state,
        Format::Json => serde_json::to_string(status)?,
        Format::Waybar => {
            let mut tooltip = vec![format!("mousecurve: {state}")];
            tooltip.extend(status::lines(status));
            serde_json::to_string(&serde_json::json!({
                "text": state,
                "alt": state,
                "class": state,
                "tooltip": tooltip.join("\n"),
            }))?
        }
    })
}

pub fn run(format: Format) -> anyhow::Result<()> {
    let mut stdout = io::stdout();
    let mut last = String::new();
    loop {
        let next = line(format, &Status::read())?;
        if next != last {
            writeln!(stdout, "{next}")?;
            last = next;
        }
        sleep(INTERVAL);
    }
}
