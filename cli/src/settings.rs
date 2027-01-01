use crate::notify;
use anyhow::Context;
use mousecurve_core::config::{self, Config, MouseIdentity};
use mousecurve_core::engine;
use std::fs;
use std::path::Path;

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
    let folder = config::folder()?;
    let _lock = config::lock(&folder)?;
    let before = Config::load(&folder)?;
    let mut config = before.clone();
    let result = edit(&mut config)?;
    config.save(&folder, &before)?;
    send(&config)?;
    Ok(result)
}

fn send_saved() -> anyhow::Result<usize> {
    let folder = config::folder()?;
    let _lock = config::lock(&folder)?;
    let config = Config::load(&folder)?;
    let applied = send(&config);
    if let Err(error) = config.create_missing(&folder) {
        eprintln!("warning: {error:#}");
    }
    applied
}

pub fn apply(notify: bool) -> anyhow::Result<()> {
    let applied = send_saved();
    if notify && let Err(error) = notify::show_new(applied.as_ref().err()) {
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

fn find_mouse(config: &Config, id: &str) -> anyhow::Result<MouseIdentity> {
    let connected = engine::mice().into_iter().map(|mouse| mouse.identity);
    let known = config.mice.iter().map(|mouse| mouse.identity.clone());
    connected
        .chain(known)
        .find(|identity| identity.id().eq_ignore_ascii_case(id))
        .with_context(|| format!("there is no mouse \"{id}\"; `mousecurvectl status` shows the IDs"))
}

pub fn set_mouse(id: &str, enabled: bool) -> anyhow::Result<()> {
    let name = change(|config| {
        let identity = find_mouse(config, id)?;
        config.mouse_mut(&identity).enabled = enabled;
        Ok(identity.name)
    })?;
    println!("{} \"{name}\"", if enabled { "enabled" } else { "disabled" });
    Ok(())
}

pub fn list_profiles() -> anyhow::Result<()> {
    let config = Config::load(&config::folder()?)?;
    for (name, _) in config.profiles.iter() {
        println!("{} {name}", if name == config.profiles.name() { "*" } else { " " });
    }
    for (name, problem) in config.profiles.broken() {
        eprintln!("warning: profile \"{name}\" has a problem: {problem}");
    }
    Ok(())
}

pub fn select_profile(name: &str) -> anyhow::Result<()> {
    change(|config| config.profiles.select(name))?;
    println!("now using \"{name}\"");
    Ok(())
}

pub fn import(file: &Path) -> anyhow::Result<()> {
    let text = fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let summary = change(|config| config.import(&text))?;
    for (index, name) in summary.profiles.iter().enumerate() {
        println!("{} \"{name}\"", if index == 0 { "now using" } else { "also imported" });
    }
    for setting in summary.left_out {
        eprintln!("warning: not imported: {setting}");
    }
    Ok(())
}
