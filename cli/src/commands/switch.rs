use mousecurve_core::config::{self, Config};

pub enum Change {
    On,
    Off,
    Toggle,
}

pub fn run(change: Change) -> anyhow::Result<()> {
    let path = config::path()?;
    let mut config = Config::load(&path)?;
    config.active = match change {
        Change::On => true,
        Change::Off => false,
        Change::Toggle => !config.active,
    };
    config.save(&path)?;
    println!("{}", if config.active { "on" } else { "off" });
    Ok(())
}
