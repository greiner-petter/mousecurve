mod attach;
mod layout;
mod maps;
mod session;

use anyhow::Context;
use clap::Parser;
use log::error;
use mousecurve_core::engine::HID_DEVICES;
use nix::unistd::Uid;
use std::fs::File;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "mousecurve-engine", version, about = "Attaches mousecurve's curve to mice; udev runs it")]
enum Command {
    #[command(about = "Attach to a HID device, like 0003:373B:1085.0008, if it is a mouse")]
    Attach { device: String },
    #[command(about = "Detach from a HID device")]
    Detach { device: String },
    #[command(about = "Attach to every mouse, starting from scratch")]
    AttachAll,
    #[command(about = "Detach from every mouse")]
    DetachAll,
    #[command(about = "Give the curve to the seat's active user; runs when the active session changes")]
    HandOver,
}

/// Starts from scratch because after an upgrade the pinned maps and programs are the old version's.
fn attach_all() -> anyhow::Result<()> {
    maps::remove()?;
    maps::prepare()?;
    let mut failed = false;
    for device in hid_devices()? {
        if let Err(error) = attach::attach(&device) {
            error!("{error:#}");
            failed = true;
        }
    }
    if failed { Err(anyhow::anyhow!("some mice failed")) } else { Ok(()) }
}

fn hid_devices() -> anyhow::Result<Vec<String>> {
    Ok(std::fs::read_dir(HID_DEVICES)?.flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect())
}

fn run(command: Command) -> anyhow::Result<()> {
    if !Uid::effective().is_root() {
        anyhow::bail!("this needs root; udev and systemd run it for you");
    }
    // udev runs one engine per device, all at once.
    let lock = File::open(maps::BPF_FS).context("opening the BPF filesystem")?;
    lock.lock().context("waiting for another engine")?;
    match command {
        Command::Attach { device } => attach::attach(&device),
        Command::Detach { device } => attach::detach(&device),
        Command::AttachAll => attach_all(),
        Command::DetachAll => maps::remove(),
        Command::HandOver => maps::prepare(),
    }
}

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).format_timestamp(None).init();
    match run(Command::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}
