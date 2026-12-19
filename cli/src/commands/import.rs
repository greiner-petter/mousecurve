use crate::commands::apply;
use anyhow::Context;
use mousecurve_core::config::{self, Config, Source};
use std::path::Path;

pub fn run(source: Source, file: &Path) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let mut config = Config::load(&config::path()?)?;
    let name = config.import(source, &text)?;
    apply::save(&config)?;
    println!("now using \"{name}\"");
    Ok(())
}
