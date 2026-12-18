use anyhow::Context;
use mousecurve_core::config::{self, Config, Source};
use std::path::Path;

pub fn run(source: Source, file: &Path) -> anyhow::Result<()> {
    let path = config::path()?;
    let text = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let mut config = Config::load(&path)?;
    let name = config.import(source, &text)?;
    config.save(&path)?;
    println!("now using \"{name}\"");
    Ok(())
}
