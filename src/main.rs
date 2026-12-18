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
