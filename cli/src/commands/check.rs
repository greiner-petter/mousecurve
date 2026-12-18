use anyhow::Context;
use mousecurve_core::config::{self, Config};
use std::path::PathBuf;

pub fn run(file: Option<PathBuf>) -> anyhow::Result<()> {
    let path = match file {
        Some(file) => file,
        None => config::path()?,
    };
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    Config::parse(&text).with_context(|| format!("{} has a problem", path.display()))?;
    println!("{} is fine", path.display());
    Ok(())
}
