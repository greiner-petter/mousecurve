use crate::engine;
use anyhow::Context;
use clap::{Subcommand, ValueEnum};
use mousecurve_core::{Axis, sample_curve};
use mousecurve_dbus::EngineProxy;
use mousecurve_profile::{Settings, rawaccel};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "List the mice the engine sees")]
    Devices,
    #[command(about = "Print your settings")]
    Show {
        #[arg(long, help = "Use the login screen settings instead of yours")]
        login_screen: bool,
    },
    #[command(about = "Replace your settings with a settings file")]
    Apply {
        file: PathBuf,
        #[arg(long, help = "Change the login screen settings instead of yours")]
        login_screen: bool,
    },
    #[command(about = "Replace your settings with a Raw Accel settings.json")]
    ImportRawaccel { file: PathBuf },
    #[command(about = "Write your settings as a Raw Accel settings.json")]
    ExportRawaccel { file: Option<PathBuf> },
    #[command(about = "Print a profile's curve as a table")]
    Curve {
        #[arg(long)]
        profile: Option<String>,
        #[arg(long, value_enum, default_value_t = AxisChoice::Horizontal)]
        axis: AxisChoice,
        #[arg(long, default_value_t = 100.0)]
        max_speed: f64,
        #[arg(long, default_value_t = 20)]
        steps: u32,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum AxisChoice {
    Horizontal,
    Vertical,
}

impl From<AxisChoice> for Axis {
    fn from(choice: AxisChoice) -> Self {
        match choice {
            AxisChoice::Horizontal => Axis::X,
            AxisChoice::Vertical => Axis::Y,
        }
    }
}

pub fn run(command: Command) -> anyhow::Result<()> {
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(execute(command))
}

async fn fetch(engine: &EngineProxy<'_>, login_screen: bool) -> anyhow::Result<(u64, Settings)> {
    let (version, document) =
        if login_screen { engine.get_default_settings().await? } else { engine.get_settings().await? };
    Ok((version, Settings::parse(&document)?))
}

async fn store(engine: &EngineProxy<'_>, settings: &Settings, login_screen: bool) -> anyhow::Result<u64> {
    let document = settings.to_toml();
    let (version, _) = fetch(engine, login_screen).await?;
    Ok(if login_screen {
        engine.set_default_settings(version, &document).await?
    } else {
        engine.set_settings(version, &document).await?
    })
}

fn write_output(file: Option<PathBuf>, text: &str) -> anyhow::Result<()> {
    match file {
        Some(path) => std::fs::write(&path, text).with_context(|| format!("writing {}", path.display())),
        None => {
            println!("{text}");
            Ok(())
        }
    }
}

fn read_input(file: &PathBuf) -> anyhow::Result<String> {
    std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))
}

async fn execute(command: Command) -> anyhow::Result<()> {
    let engine = engine::connect().await?;
    match command {
        Command::Devices => {
            for device in engine.list_devices().await? {
                let state = if device.grabbed { "active" } else { "passthrough" };
                println!(
                    "{:<10} {:04x}:{:04x}  {:<12} {}",
                    device.id, device.vendor, device.product, state, device.name
                );
            }
        }
        Command::Show { login_screen } => {
            let (version, settings) = fetch(&engine, login_screen).await?;
            println!("# version {version}\n{}", settings.to_toml());
        }
        Command::Apply { file, login_screen } => {
            let settings = Settings::parse(&read_input(&file)?)?;
            let version = store(&engine, &settings, login_screen).await?;
            println!("applied version {version}");
        }
        Command::ImportRawaccel { file } => {
            let settings = rawaccel::import(&read_input(&file)?)?;
            let version = store(&engine, &settings, false).await?;
            println!("imported {} profiles as version {version}", settings.profiles.len());
        }
        Command::ExportRawaccel { file } => {
            let (_, settings) = fetch(&engine, false).await?;
            write_output(file, &rawaccel::export(&settings))?;
        }
        Command::Curve { profile, axis, max_speed, steps } => {
            let (_, settings) = fetch(&engine, false).await?;
            let chosen = match &profile {
                Some(name) => settings.profile(name).with_context(|| format!("no profile named {name}"))?,
                None => settings.profiles.first().context("no profiles")?,
            };
            let speeds = (0..=steps).map(|step| max_speed * f64::from(step) / f64::from(steps.max(1)));
            println!("{:>12} {:>12} {:>12} {:>12}", "input", "sensitivity", "output", "gain");
            for point in sample_curve(chosen, axis.into(), speeds) {
                println!(
                    "{:>12.3} {:>12.4} {:>12.3} {:>12.4}",
                    point.input_speed, point.sensitivity, point.output_speed, point.gain
                );
            }
        }
    }
    Ok(())
}
