mod attach;
mod layout;
mod maps;
mod session;
mod skel {
    include!(concat!(env!("OUT_DIR"), "/mousecurve.skel.rs"));
}

use anyhow::{Context, bail};
use clap::Parser;
use mousecurve_core::engine::HID_DEVICES;
use nix::unistd::Uid;
use std::fs::{self, File};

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

// After an upgrade, the pinned maps and programs are still the old version's.
fn attach_all() -> anyhow::Result<()> {
    maps::remove()?;
    let mut failed = false;
    for entry in fs::read_dir(HID_DEVICES)?.flatten() {
        if let Err(error) = attach::attach(&entry.file_name().to_string_lossy()) {
            eprintln!("{error:#}");
            failed = true;
        }
    }
    if failed {
        bail!("some mice failed");
    }
    Ok(())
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
        Command::AttachAll => attach_all(),
        Command::DetachAll => maps::remove(),
        Command::HandOver => maps::hand_over(),
    }
}
