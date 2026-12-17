//! Profiles are global: each one is a file of its own, and exactly one of
//! them, named in `settings.toml`, applies to every mouse.

use super::{read_small, write_atomic};
use crate::accel::{Profile, validate_profile};
use anyhow::{Context, anyhow, bail};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_NAME_CHARS: usize = 64;
const EXTENSION: &str = "toml";

pub fn check_name(name: &str) -> anyhow::Result<()> {
    if name.trim().is_empty() {
        bail!("a profile needs a name");
    }
    if name.chars().count() > MAX_NAME_CHARS {
        bail!("a profile name can have at most {MAX_NAME_CHARS} characters");
    }
    if name.starts_with('.') || name.contains('/') || name.chars().any(char::is_control) {
        bail!("a profile name can not contain \"/\" or start with \".\"");
    }
    Ok(())
}

pub fn path(directory: &Path, name: &str) -> PathBuf {
    directory.join(format!("{name}.{EXTENSION}"))
}

/// The names of all profiles, sorted the way people read them.
pub fn list(directory: &Path) -> anyhow::Result<Vec<String>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("reading {}", directory.display())),
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()? != EXTENSION {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_owned();
            check_name(&name).is_ok().then_some(name)
        })
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

pub fn parse(name: &str, text: &str) -> anyhow::Result<Profile> {
    let mut profile: Profile = toml::from_str(text)?;
    profile.name = name.to_owned();
    validate(&profile)?;
    Ok(profile)
}

pub fn validate(profile: &Profile) -> anyhow::Result<()> {
    validate_profile(profile)
        .map_err(|errors| anyhow!(errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")))
}

pub fn to_toml(profile: &Profile) -> String {
    toml::to_string_pretty(profile).unwrap_or_default()
}

pub fn load(directory: &Path, name: &str) -> anyhow::Result<Profile> {
    check_name(name)?;
    let file = path(directory, name);
    let text = read_small(&file).with_context(|| format!("reading {}", file.display()))?;
    let text = text.ok_or_else(|| anyhow!("there is no profile named \"{name}\""))?;
    parse(name, &text).with_context(|| format!("profile \"{name}\" has a problem"))
}

pub fn save(directory: &Path, profile: &Profile) -> anyhow::Result<()> {
    check_name(&profile.name)?;
    validate(profile)?;
    write_atomic(&path(directory, &profile.name), &to_toml(profile))
}

pub fn delete(directory: &Path, name: &str) -> anyhow::Result<()> {
    check_name(name)?;
    let file = path(directory, name);
    fs::remove_file(&file).with_context(|| format!("deleting {}", file.display()))
}

pub fn rename(directory: &Path, from: &str, to: &str) -> anyhow::Result<()> {
    check_name(from)?;
    check_name(to)?;
    let target = path(directory, to);
    if target.exists() {
        bail!("there already is a profile named \"{to}\"");
    }
    fs::rename(path(directory, from), &target).with_context(|| format!("renaming profile \"{from}\""))
}

/// `base`, or `base 2`, `base 3`, … whichever is not taken yet.
pub fn free_name(directory: &Path, base: &str) -> String {
    let base = base.trim();
    let base = if check_name(base).is_ok() { base.to_owned() } else { "Profile".to_owned() };
    (1..)
        .map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") })
        .find(|name| !path(directory, name).exists())
        .unwrap_or(base)
}
