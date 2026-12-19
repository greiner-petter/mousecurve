use crate::commands::apply;
use mousecurve_core::config::{self, Config};

pub enum Change {
    On,
    Off,
    Toggle,
}

pub fn run(change: Change) -> anyhow::Result<()> {
    let mut config = Config::load(&config::path()?)?;
    config.active = match change {
        Change::On => true,
        Change::Off => false,
        Change::Toggle => !config.active,
    };
    apply::save(&config)?;
    println!("{}", if config.active { "on" } else { "off" });
    Ok(())
}
