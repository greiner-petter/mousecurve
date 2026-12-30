use crate::session;
use anyhow::Context;
use libbpf_rs::{MapHandle, MapType, libbpf_sys};
use log::info;
use mousecurve_core::engine::{
    self, LINKS, MAX_MICE, MICE_PIN, MouseId, MouseParams, PARAMS_PIN, PIN_ROOT, Params, STATS_PIN, Stats,
};
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
use std::path::Path;

pub const BPF_FS: &str = "/sys/fs/bpf";
const ROOT: u32 = 0;

fn set_mode(path: &str, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// systemd mounts the BPF filesystem as 0700; users need to pass through it to reach the curve.
fn open_folders() -> io::Result<()> {
    let mode = fs::metadata(BPF_FS)?.permissions().mode();
    if mode & 0o011 != 0o011 {
        set_mode(BPF_FS, mode | 0o011)?;
    }
    fs::create_dir_all(LINKS)?;
    set_mode(PIN_ROOT, 0o755)?;
    set_mode(LINKS, 0o755)
}

fn create(pin: &str, kind: MapType, key: usize, value: usize, entries: usize) -> anyhow::Result<()> {
    if Path::new(pin).exists() {
        return Ok(());
    }
    let options =
        libbpf_sys::bpf_map_create_opts { sz: size_of::<libbpf_sys::bpf_map_create_opts>() as _, ..Default::default() };
    let name = Path::new(pin).file_name();
    MapHandle::create(kind, name, key as u32, value as u32, entries as u32, &options)
        .and_then(|mut map| map.pin(pin))
        .with_context(|| format!("creating {pin}"))
}

/// Creates the shared maps if needed and gives them to the user at the seat, whose service then applies their curve.
/// New maps belong to root and hold no curve, like those of a user who left.
pub fn prepare() -> anyhow::Result<()> {
    open_folders().with_context(|| format!("preparing {PIN_ROOT}"))?;
    create(PARAMS_PIN, MapType::Array, size_of::<u32>(), size_of::<Params>(), 1)?;
    create(MICE_PIN, MapType::Hash, size_of::<MouseId>(), size_of::<MouseParams>(), MAX_MICE)?;
    create(STATS_PIN, MapType::Array, size_of::<u32>(), size_of::<Stats>(), 1)?;

    let user = session::seat_user();
    let (uid, gid) = user.as_ref().map_or((ROOT, ROOT), |user| (user.uid.as_raw(), user.gid.as_raw()));
    if fs::metadata(PARAMS_PIN)?.uid() == uid {
        return Ok(());
    }
    engine::switch_off()?;
    for (pin, mode) in [(STATS_PIN, 0o400), (MICE_PIN, 0o600), (PARAMS_PIN, 0o600)] {
        set_mode(pin, mode)?;
        chown(pin, Some(uid), Some(gid)).with_context(|| format!("handing over {pin}"))?;
    }
    info!("handed the curve to {}", user.as_ref().map_or("nobody", |user| user.name.as_str()));
    if let Some(user) = &user {
        session::start_service(user);
    }
    Ok(())
}

/// Detaches every mouse and forgets the curve.
pub fn remove() -> anyhow::Result<()> {
    match fs::remove_dir_all(PIN_ROOT) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("removing {PIN_ROOT}"))
        }
        _ => Ok(()),
    }
}
