use anyhow::{Context, bail};
use clap::Parser;
use mousecurve_engine::{attach, maps, session};
use nix::unistd::Uid;
use std::fs::File;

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

fn main() -> anyhow::Result<()> {
    let command = Command::parse();
    if !Uid::effective().is_root() {
        bail!("this needs root; udev and systemd run it for you");
    }
    // udev runs one engine per device, all at once.
    let lock = File::open(maps::BPF_FS).context("opening the BPF filesystem")?;
    lock.lock().context("waiting for another engine")?;
    match command {
        Command::Attach { device } => attach::attach(&device),
        Command::Detach { device } => attach::detach(&device),
        Command::AttachAll => attach::attach_all(),
        Command::DetachAll => maps::remove(),
        Command::HandOver => {
            let owner_changed = maps::hand_over()?;
            if owner_changed {
                session::start_service();
            }
            Ok(())
        }
    }
}
