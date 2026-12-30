use crate::notify;
use anyhow::Context;
use mousecurve_core::config::{self, Config, Source};
use mousecurve_core::engine;
use std::fs;
use std::path::{Path, PathBuf};

fn load() -> anyhow::Result<Config> {
    Config::load(&config::path()?)
}

/// At login the user's service can run before the engine hands them the mice; the hand-over applies it again.
fn send(config: &Config) -> anyhow::Result<usize> {
    match engine::apply(config) {
        Ok(0) => eprintln!("warning: no mouse has the engine attached yet"),
        Ok(mice) => return Ok(mice),
        Err(error) if error.is::<engine::NotAtSeat>() => eprintln!("not applied: {error}"),
        Err(error) => return Err(error),
    }
    Ok(0)
}

fn change<T>(edit: impl FnOnce(&mut Config) -> anyhow::Result<T>) -> anyhow::Result<T> {
    let mut config = load()?;
    let result = edit(&mut config)?;
    config.save(&config::path()?)?;
    send(&config)?;
    Ok(result)
}

pub fn apply(notify: bool) -> anyhow::Result<()> {
    let applied = load().and_then(|config| send(&config));
    if notify && let Err(error) = notify::show_new() {
        eprintln!("warning: no notification: {error:#}");
    }
    match applied? {
        0 => {}
        1 => println!("applied to 1 mouse"),
        mice => println!("applied to {mice} mice"),
    }
    Ok(())
}

pub fn set_active(active: impl FnOnce(bool) -> bool) -> anyhow::Result<()> {
    let active = change(|config| {
        config.active = active(config.active);
        Ok(config.active)
    })?;
    println!("{}", if active { "on" } else { "off" });
    Ok(())
}

pub fn list_profiles() -> anyhow::Result<()> {
    let config = load()?;
    for (name, _) in config.profiles.iter() {
        println!("{} {name}", if name == config.profiles.name() { "*" } else { " " });
    }
    Ok(())
}

pub fn select_profile(name: &str) -> anyhow::Result<()> {
    change(|config| config.profiles.select(name))?;
    println!("now using \"{name}\"");
    Ok(())
}

pub fn import(source: Source, file: &Path) -> anyhow::Result<()> {
    let text = fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let summary = change(|config| config.import(source, &text))?;
    for (index, name) in summary.profiles.iter().enumerate() {
        println!("{} \"{name}\"", if index == 0 { "now using" } else { "also imported" });
    }
    for setting in summary.left_out {
        eprintln!("warning: not imported: {setting}");
    }
    Ok(())
}

pub fn check(file: Option<PathBuf>) -> anyhow::Result<()> {
    let in_use = config::path()?;
    if file.is_none() && !in_use.exists() {
        println!("there is no settings file yet, so the defaults are in use");
        return Ok(());
    }
    let path = file.unwrap_or(in_use);
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    Config::parse(&text).with_context(|| format!("{} has a problem", path.display()))?;
    println!("{} is fine", path.display());
    Ok(())
}
