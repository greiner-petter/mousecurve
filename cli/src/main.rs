use anyhow::Context;
use clap::{Parser, Subcommand};
use mousecurve_core::config::{self, Config, Source};
use mousecurve_core::ipc::{self, Message};
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "mousecurvectl", version, about = "Control mousecurve's engine and import curves")]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Show what the engine is doing")]
    Status,
    #[command(about = "Take the curve from a Raw Accel settings.json")]
    ImportRawaccel { file: PathBuf },
    #[command(about = "Take the curve from a YeetMouse yeetmouse.conf")]
    ImportYeetmouse { file: PathBuf },
}

fn main() -> anyhow::Result<()> {
    match Arguments::parse().command {
        Command::Status => status()?,
        Command::ImportRawaccel { file } => import(Source::RawAccel, &file)?,
        Command::ImportYeetmouse { file } => import(Source::YeetMouse, &file)?,
    }
    Ok(())
}

fn import(source: Source, file: &Path) -> anyhow::Result<()> {
    let path = config::path()?;
    let text = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let mut config = Config::load(&path)?;
    let name = config.import(source, &text)?;
    config.save(&path)?;
    println!("now using \"{name}\"");
    Ok(())
}

fn status() -> anyhow::Result<()> {
    let path = ipc::socket_path()?;
    let stream = UnixStream::connect(&path).context("the engine is not running")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let Ok(Message::Status(status)) = Message::from_line(&line) else {
        anyhow::bail!("the engine sent something unexpected");
    };
    if status.missing_access {
        println!("no access to the mice or /dev/uinput yet: restart, or run `sudo udevadm trigger`");
    }
    if !status.problem.is_empty() {
        println!("problem: {}", status.problem);
    }
    for mouse in status.mice {
        let state = match (mouse.accelerated, mouse.held_elsewhere) {
            (true, _) => "accelerated",
            (false, true) => "held by another program",
            (false, false) => "untouched",
        };
        println!("{:04x}:{:04x}  {state:<24} {}", mouse.vendor, mouse.product, mouse.name);
    }
    Ok(())
}
