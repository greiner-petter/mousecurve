use mousecurve_core::config::{self, Config};
use mousecurve_core::engine;

/// At login the user's service can run before the engine hands them the mice; the hand-over applies it again.
pub fn apply(config: &Config) -> anyhow::Result<usize> {
    match engine::apply(config) {
        Ok(0) => eprintln!("warning: no mouse has the engine attached yet"),
        Ok(mice) => return Ok(mice),
        Err(error) if error.is::<engine::NotAtSeat>() => eprintln!("not applied: {error}"),
        Err(error) => return Err(error),
    }
    Ok(0)
}

pub fn save(config: &Config) -> anyhow::Result<()> {
    config.save(&config::path()?)?;
    apply(config).map(drop)
}

pub fn run() -> anyhow::Result<()> {
    let config = Config::load(&config::path()?)?;
    let mice = apply(&config)?;
    if mice > 0 {
        println!("applied to {mice} mice");
    }
    Ok(())
}
