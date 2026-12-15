use anyhow::Context;
use clap::Subcommand;
use mousecurve::config::{self, Paths, Settings, profiles, rawaccel};
use mousecurve::ipc::{self, Message};
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Run the engine that applies the active profile (the user service does this)")]
    Engine,
    #[command(about = "List the profiles, marking the active one")]
    Profiles,
    #[command(about = "Make a profile active for every mouse")]
    Use { profile: String },
    #[command(about = "Show what the engine is doing")]
    Status,
    #[command(about = "Add the profiles from a Raw Accel settings.json")]
    ImportRawaccel { file: PathBuf },
}

pub fn run(command: Command) -> anyhow::Result<()> {
    let paths = Paths::locate()?;
    config::prepare(&paths)?;
    match command {
        Command::Engine => unreachable!("main runs the engine"),
        Command::Profiles => {
            let active = Settings::load(&paths.settings)?.profile;
            for name in profiles::list(&paths.profiles)? {
                println!("{} {name}", if name == active { "*" } else { " " });
            }
        }
        Command::Use { profile } => {
            config::activate(&paths, &profile)?;
            println!("using \"{profile}\"");
        }
        Command::Status => status()?,
        Command::ImportRawaccel { file } => {
            let text = std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
            for name in import(&paths, &text)? {
                println!("added profile \"{name}\"");
            }
        }
    }
    Ok(())
}

/// Adds the file's profiles under names that are still free, and its mouse
/// settings for mice that have none yet. Returns the new profile names.
pub fn import(paths: &Paths, json: &str) -> anyhow::Result<Vec<String>> {
    let imported = rawaccel::import(json)?;
    let mut names = Vec::new();
    for mut profile in imported.profiles {
        profile.name = profiles::free_name(&paths.profiles, &profile.name);
        profiles::save(&paths.profiles, &profile)?;
        names.push(profile.name);
    }
    let mut settings = Settings::load(&paths.settings)?;
    for mouse in imported.mice {
        if settings.mouse(&mouse.identity()).is_none() {
            settings.mice.push(mouse);
        }
    }
    settings.save(&paths.settings)?;
    Ok(names)
}

fn status() -> anyhow::Result<()> {
    let path = ipc::socket_path().context("XDG_RUNTIME_DIR is not set")?;
    let stream = UnixStream::connect(&path).context("the engine is not running")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let Ok(Message::Status(status)) = serde_json::from_str(&line) else {
        anyhow::bail!("the engine sent something unexpected");
    };
    println!("profile: {}", status.profile);
    if !status.problem.is_empty() {
        println!("problem: {}", status.problem);
    }
    for mouse in status.mice {
        let state = if mouse.accelerated { "accelerated" } else { "untouched" };
        println!("{:04x}:{:04x}  {state:<12} {}", mouse.vendor, mouse.product, mouse.name);
    }
    Ok(())
}
