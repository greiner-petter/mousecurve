mod notify;
mod settings;
mod status;

use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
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
    #[command(about = "Accelerate a mouse that was disabled")]
    Enable {
        #[arg(help = "The mouse's ID, as status shows it")]
        id: String,
    },
    #[command(about = "Leave one mouse without the curve")]
    Disable {
        #[arg(help = "The mouse's ID, as status shows it")]
        id: String,
    },
    #[command(about = "List the profiles, or switch every mouse to one")]
    Profile { name: Option<String> },
    #[command(about = "Add and use the profiles from a Raw Accel or YeetMouse settings file")]
    Import { file: PathBuf },
    #[command(about = "Print the completion script for a shell", hide = true)]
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
        Command::Enable { id } => settings::set_mouse(&id, true),
        Command::Disable { id } => settings::set_mouse(&id, false),
        Command::Profile { name: None } => settings::list_profiles(),
        Command::Profile { name: Some(name) } => settings::select_profile(&name),
        Command::Import { file } => settings::import(&file),
        Command::Completions { shell } => {
            clap_complete::generate(shell, &mut Arguments::command(), "mousecurvectl", &mut io::stdout());
            Ok(())
        }
    }
}
