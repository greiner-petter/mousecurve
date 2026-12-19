mod commands {
    pub mod apply;
    pub mod check;
    pub mod docs;
    pub mod import;
    pub mod speed;
    pub mod status;
    pub mod switch;
    pub mod watch;
}

use clap::{Parser, Subcommand};
use clap_complete::Shell;
use commands::{apply, check, docs, import, speed, status, switch, watch};
use mousecurve_core::config::Source;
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
        #[arg(long, value_enum, default_value_t = watch::Format::Text)]
        format: watch::Format,
    },
    #[command(about = "Apply the settings file to every mouse; runs at login")]
    Apply,
    #[command(about = "Turn acceleration on")]
    On,
    #[command(about = "Turn acceleration off; mice keep moving, without the curve")]
    Off,
    #[command(about = "Turn acceleration on if it is off, and off if it is on")]
    Toggle,
    #[command(about = "Print the mouse's speed in counts per millisecond while it moves")]
    Speed,
    #[command(about = "Check a settings file, by default the one in use")]
    Check { file: Option<PathBuf> },
    #[command(about = "Take the curve from a Raw Accel settings.json")]
    ImportRawaccel { file: PathBuf },
    #[command(about = "Take the curve from a YeetMouse yeetmouse.conf")]
    ImportYeetmouse { file: PathBuf },
    #[command(about = "Print the completion script for a shell")]
    Completions { shell: Shell },
    #[command(hide = true)]
    Manual { directory: PathBuf },
}

fn main() -> anyhow::Result<()> {
    match Arguments::parse().command {
        Command::Status { json } => status::run(json),
        Command::Watch { format } => watch::run(format),
        Command::Apply => apply::run(),
        Command::On => switch::run(switch::Change::On),
        Command::Off => switch::run(switch::Change::Off),
        Command::Toggle => switch::run(switch::Change::Toggle),
        Command::Speed => speed::run(),
        Command::Check { file } => check::run(file),
        Command::ImportRawaccel { file } => import::run(Source::RawAccel, &file),
        Command::ImportYeetmouse { file } => import::run(Source::YeetMouse, &file),
        Command::Completions { shell } => docs::completions::<Arguments>(shell),
        Command::Manual { directory } => docs::manual::<Arguments>(&directory),
    }
}
