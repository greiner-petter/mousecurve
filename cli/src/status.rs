use clap::ValueEnum;
use mousecurve_core::status::Status;
use std::thread::sleep;
use std::time::Duration;

const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    Text,
    Json,
    Waybar,
}

fn details(status: &Status) -> Vec<String> {
    let mut lines = Vec::from_iter(status.profile.as_ref().map(|name| format!("profile: {name}")));
    lines.extend(status.problem.clone());
    for entry in &status.mice {
        let identity = &entry.mouse.identity;
        let state = entry.state.to_string();
        let mut line = format!("{}  {state:<16} {}", identity.id(), identity.name);
        if let Some(problem) = &entry.mouse.problem {
            line += &format!(": {problem}");
        }
        lines.push(line);
    }
    lines
}

pub fn print(json: bool) -> anyhow::Result<()> {
    let status = Status::read();
    if json {
        println!("{}", serde_json::to_string(&status)?);
        return Ok(());
    }
    println!("acceleration: {}", status.state);
    for line in details(&status) {
        println!("{line}");
    }
    Ok(())
}

fn line(format: Format, status: &Status) -> anyhow::Result<String> {
    let state = status.state.to_string();
    Ok(match format {
        Format::Text => state,
        Format::Json => serde_json::to_string(status)?,
        Format::Waybar => {
            let mut tooltip = vec![format!("mousecurve: {state}")];
            tooltip.extend(details(status));
            serde_json::to_string(&serde_json::json!({
                "text": state,
                "alt": state,
                "class": state,
                "tooltip": tooltip.join("\n"),
            }))?
        }
    })
}

pub fn watch(format: Format) -> anyhow::Result<()> {
    let mut last = String::new();
    loop {
        let next = line(format, &Status::read())?;
        if next != last {
            println!("{next}");
            last = next;
        }
        sleep(INTERVAL);
    }
}
