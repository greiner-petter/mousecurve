use anyhow::Context;
use mousecurve_core::config::{self, Config};
use mousecurve_core::engine;
use std::path::PathBuf;

pub fn run(file: Option<PathBuf>) -> anyhow::Result<()> {
    let path = match file {
        Some(file) => file,
        None => config::path()?,
    };
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let config = Config::parse(&text).with_context(|| format!("{} has a problem", path.display()))?;
    for feature in engine::unsupported(&config.curve) {
        println!("the kernel engine ignores {feature}");
    }
    println!("{} is fine", path.display());
    Ok(())
}
