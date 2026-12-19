use mousecurve_core::config::{self, Config};
use mousecurve_core::engine;

pub fn apply(config: &Config) -> anyhow::Result<()> {
    for feature in engine::unsupported(&config.curve) {
        eprintln!("warning: the kernel engine ignores {feature}");
    }
    let mice = engine::apply(config)?;
    if mice == 0 {
        eprintln!("warning: no mouse has the engine attached yet");
    }
    Ok(())
}

pub fn save(config: &Config) -> anyhow::Result<()> {
    config.save(&config::path()?)?;
    apply(config)
}

pub fn run() -> anyhow::Result<()> {
    let config = Config::load(&config::path()?)?;
    apply(&config)?;
    println!("applied to {} mice", engine::attached().len());
    Ok(())
}
