mod attach;
mod layout;
mod session;

use clap::Parser;
use log::error;
use mousecurve_core::engine::{HID_DEVICES, attached};
use nix::unistd::Uid;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "mousecurve-engine", version, about = "Attaches mousecurve's curve to mice; udev runs it")]
enum Command {
    #[command(about = "Attach to a HID device, like 0003:373B:1085.0008, if it is a mouse")]
    Attach { device: String },
    #[command(about = "Detach from a HID device")]
    Detach { device: String },
    #[command(about = "Attach to every mouse")]
    AttachAll,
    #[command(about = "Detach from every mouse")]
    DetachAll,
    #[command(hide = true)]
    ReadConfig { path: PathBuf },
}

fn each(devices: impl IntoIterator<Item = String>, action: fn(&str) -> anyhow::Result<()>) -> anyhow::Result<()> {
    let mut failed = false;
    for device in devices {
        if let Err(error) = action(&device) {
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
    if !matches!(command, Command::ReadConfig { .. }) && !Uid::effective().is_root() {
        anyhow::bail!("loading BPF programs needs root; udev runs this for you");
    }
    match command {
        Command::Attach { device } => attach::attach(&device),
        Command::Detach { device } => attach::detach(&device),
        Command::AttachAll => each(hid_devices()?, attach::attach),
        Command::DetachAll => each(attached().into_iter().map(|mouse| mouse.device), attach::detach),
        Command::ReadConfig { path } => session::print_config(&path),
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
