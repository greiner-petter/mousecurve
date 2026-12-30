mod notify;
mod settings;
mod speed;
mod status;

use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use mousecurve_core::config::Source;
use nix::sys::signal::{SigHandler, Signal, signal};
use std::io;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "mousecurvectl", version, about)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Show which mice have the curve")]
    Status {
        #[arg(long, help = "Print the status as JSON")]
        json: bool,
    },
    #[command(about = "Print a line whenever the state changes, for status bars")]
    Watch {
        #[arg(long, value_enum, default_value_t = status::Format::Text)]
        format: status::Format,
    },
    #[command(about = "Apply the settings file to every mouse; runs at login")]
    Apply {
        #[arg(long, help = "Also send a notification about whatever changed")]
        notify: bool,
    },
    #[command(about = "Turn acceleration on")]
    On,
    #[command(about = "Turn acceleration off; mice keep moving, without the curve")]
    Off,
    #[command(about = "Turn acceleration on if it is off, and off if it is on")]
    Toggle,
    #[command(about = "List the profiles, or switch every mouse to one")]
    Profile { name: Option<String> },
    #[command(about = "Print the speed of accelerated mice in counts per millisecond while they move")]
    Speed,
    #[command(about = "Check a settings file, by default the one in use")]
    Check { file: Option<PathBuf> },
    #[command(about = "Add the profiles from a Raw Accel settings.json and use the first")]
    ImportRawaccel { file: PathBuf },
    #[command(about = "Add the curve from a YeetMouse yeetmouse.conf as a profile and use it")]
    ImportYeetmouse { file: PathBuf },
    #[command(about = "Print the completion script for a shell")]
    Completions { shell: Shell },
}

fn main() -> anyhow::Result<()> {
    // Rust ignores SIGPIPE, which turns `mousecurvectl status | head` into a panic.
    // SAFETY: the default action runs no handler, and no other thread exists yet.
    unsafe { signal(Signal::SIGPIPE, SigHandler::SigDfl) }?;
    match Arguments::parse().command {
        Command::Status { json } => status::print(json),
        Command::Watch { format } => status::watch(format),
        Command::Apply { notify } => settings::apply(notify),
        Command::On => settings::set_active(|_| true),
        Command::Off => settings::set_active(|_| false),
        Command::Toggle => settings::set_active(|active| !active),
        Command::Profile { name: None } => settings::list_profiles(),
        Command::Profile { name: Some(name) } => settings::select_profile(&name),
        Command::Speed => speed::print(),
        Command::Check { file } => settings::check(file),
        Command::ImportRawaccel { file } => settings::import(Source::RawAccel, &file),
        Command::ImportYeetmouse { file } => settings::import(Source::YeetMouse, &file),
        Command::Completions { shell } => {
            clap_complete::generate(shell, &mut Arguments::command(), "mousecurvectl", &mut io::stdout());
            Ok(())
        }
    }
}
