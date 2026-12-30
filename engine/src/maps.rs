use crate::session;
use anyhow::Context;
use mousecurve_core::engine::{self, FAILURES, LINKS, MICE_PIN, PARAMS_PIN, PIN_ROOT, STATS_PIN};
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
use std::path::Path;

pub const BPF_FS: &str = "/sys/fs/bpf";
const ROOT: u32 = 0;

pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

// systemd mounts the BPF filesystem as 0700.
pub fn open_folders() -> io::Result<()> {
    let mode = fs::metadata(BPF_FS)?.permissions().mode();
    if mode & 0o011 != 0o011 {
        set_mode(BPF_FS, mode | 0o011)?;
    }
    fs::create_dir_all(LINKS)?;
    set_mode(PIN_ROOT, 0o755)?;
    set_mode(LINKS, 0o755)
}

pub fn hand_over() -> anyhow::Result<bool> {
    if !Path::new(PARAMS_PIN).exists() {
        return Ok(false);
    }
    let user = session::seat_user();
    let (uid, gid) = user.as_ref().map_or((ROOT, ROOT), |user| (user.uid.as_raw(), user.gid.as_raw()));
    if fs::metadata(PARAMS_PIN)?.uid() == uid {
        return Ok(false);
    }
    engine::switch_off()?;
    for (pin, mode) in [(STATS_PIN, 0o400), (MICE_PIN, 0o600), (PARAMS_PIN, 0o600)] {
        set_mode(pin, mode)?;
        chown(pin, Some(uid), Some(gid)).with_context(|| format!("handing over {pin}"))?;
    }
    eprintln!("handed the curve to {}", user.as_ref().map_or("nobody", |user| user.name.as_str()));
    Ok(true)
}

pub fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    result.or_else(|error| if error.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
}

pub fn remove() -> anyhow::Result<()> {
    for folder in [PIN_ROOT, FAILURES] {
        ignore_missing(fs::remove_dir_all(folder)).with_context(|| format!("removing {folder}"))?;
    }
    Ok(())
}
