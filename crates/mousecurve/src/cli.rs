use crate::engine;
use anyhow::Context;
use clap::{Subcommand, ValueEnum};
use mousecurve_core::{Axis, sample_curve};
use mousecurve_profile::{Settings, rawaccel, settings_path};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "List the mice the engine sees")]
    Devices,
    #[command(about = "Print your settings")]
    Show,
    #[command(about = "Replace your settings with a settings file")]
    Apply { file: PathBuf },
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
    let path = settings_path()?;
    match command {
        Command::Devices => {
            tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(list_devices())?;
        }
        Command::Show => {
            println!("# {}\n{}", path.display(), Settings::load(&path)?.to_toml());
        }
        Command::Apply { file } => {
            let settings = Settings::parse(&read_input(&file)?)?;
            settings.save(&path)?;
            println!("saved to {}", path.display());
        }
        Command::ImportRawaccel { file } => {
            let settings = rawaccel::import(&read_input(&file)?)?;
            settings.save(&path)?;
            println!("imported {} profiles into {}", settings.profiles.len(), path.display());
        }
        Command::ExportRawaccel { file } => {
            write_output(file, &rawaccel::export(&Settings::load(&path)?))?;
        }
        Command::Curve { profile, axis, max_speed, steps } => {
            let settings = Settings::load(&path)?;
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

async fn list_devices() -> anyhow::Result<()> {
    let engine = engine::connect().await?;
    let problem = engine.settings_problem().await?;
    if !problem.is_empty() {
        eprintln!("the engine is ignoring your settings file: {problem}");
    }
    if !engine.active().await? {
        eprintln!("the engine is paused because another user is at the screen");
    }
    for device in engine.list_devices().await? {
        let state = if device.grabbed { "accelerated" } else { "untouched" };
        println!("{:<10} {:04x}:{:04x}  {:<12} {}", device.id, device.vendor, device.product, state, device.name);
    }
    Ok(())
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
