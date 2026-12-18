use crate::config::{self, Config, Source};
use crate::ipc::{self, Message};
use anyhow::Context;
use clap::Subcommand;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Run the engine that applies the curve (the user service does this)")]
    Engine,
    #[command(about = "Show what the engine is doing")]
    Status,
    #[command(about = "Take the curve from a Raw Accel settings.json")]
    ImportRawaccel { file: PathBuf },
    #[command(about = "Take the curve from a YeetMouse yeetmouse.conf")]
    ImportYeetmouse { file: PathBuf },
}

pub fn run(command: Command) -> anyhow::Result<()> {
    match command {
        Command::Engine => unreachable!("main runs the engine"),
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
    let Ok(Message::Status(status)) = serde_json::from_str(&line) else {
        anyhow::bail!("the engine sent something unexpected");
    };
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
