//! mousecurve shapes mouse acceleration with Raw Accel compatible curves.
//!
//! One binary does everything: `mousecurve` opens the window and
//! `mousecurve engine` runs in the background (as a systemd user service) and
//! applies the curve to every mouse. The two never talk about
//! settings directly. The window writes `~/.config/mousecurve/config.toml`, and
//! the engine reloads it when it changes. The engine only reports back
//! through a local socket: which mice it handles and, while a window is open,
//! how fast the mouse is moving.

mod accel;
mod cli;
mod config;
mod engine;
mod gui;
mod ipc;
#[cfg(test)]
mod tests;

use clap::Parser;

#[derive(Parser)]
#[command(name = "mousecurve", version, about = "Shape how your mouse accelerates")]
struct Arguments {
    #[command(subcommand)]
    command: Option<cli::Command>,
}

fn main() -> anyhow::Result<()> {
    match Arguments::parse().command {
        None => {
            gui::run();
            Ok(())
        }
        Some(cli::Command::Engine) => engine::run(),
        Some(command) => cli::run(command),
    }
}
