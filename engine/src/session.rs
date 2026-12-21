use anyhow::Context;
use log::{info, warn};
use mousecurve_core::engine::{self, Params};
use nix::libc;
use nix::unistd::{Uid, User};
use std::ffi::{CString, c_char, c_int};
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

const DEFAULT_SEAT: &str = "seat0";
// systemd's default SYSTEM_UID_MAX is 999; logind reports greeters like gdm as the active user too.
const FIRST_REGULAR_UID: u32 = 1000;

#[link(name = "systemd")]
unsafe extern "C" {
    fn sd_seat_get_active(seat: *const c_char, session: *mut *mut c_char, uid: *mut libc::uid_t) -> c_int;
}

fn active_user(seat: &str) -> Option<User> {
    let seat = CString::new(seat).ok()?;
    let mut uid: libc::uid_t = 0;
    // SAFETY: seat is a valid C string for the call, sd_seat_get_active accepts a null session, and it writes
    // one uid_t through uid, which outlives the call.
    let result = unsafe { sd_seat_get_active(seat.as_ptr(), std::ptr::null_mut(), &mut uid) };
    if result < 0 {
        return None;
    }
    User::from_uid(Uid::from_raw(uid)).ok().flatten()
}

pub fn seat_user() -> Option<User> {
    let seat = std::env::var("ID_SEAT").unwrap_or_else(|_| DEFAULT_SEAT.to_owned());
    active_user(&seat).filter(|user| user.uid.as_raw() >= FIRST_REGULAR_UID)
}

/// Only the owner may change or watch the curve; with nobody at the seat, root owns it.
pub fn give(directory: &Path, user: Option<&User>) -> io::Result<()> {
    let (uid, gid) = user.map_or((0, 0), |user| (user.uid.as_raw(), user.gid.as_raw()));
    for (name, mode) in [("params", 0o600), ("stats", 0o400)] {
        let path = directory.join(name);
        fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
        chown(&path, Some(uid), Some(gid))?;
    }
    Ok(())
}

/// The user's own service applies their curve, so their settings path and permissions hold.
pub fn start_service(user: &User) {
    let started = Command::new("systemctl")
        .args(["--user", "start", "--no-block", "mousecurve.service"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("XDG_RUNTIME_DIR", format!("/run/user/{}", user.uid))
        .uid(user.uid.as_raw())
        .gid(user.gid.as_raw())
        .status();
    match started {
        Ok(status) if status.success() => {}
        Ok(status) => warn!("starting {}'s mousecurve.service: {status}", user.name),
        Err(error) => warn!("starting {}'s mousecurve.service: {error}", user.name),
    }
}

/// Mice left to another user pass through until the new user's service applies their curve.
pub fn hand_over() -> anyhow::Result<()> {
    let user = seat_user();
    let uid = user.as_ref().map_or(0, |user| user.uid.as_raw());
    let mut moved = false;
    for mouse in engine::attached() {
        let directory = engine::pin_directory(&mouse.device);
        let params = directory.join("params");
        if fs::metadata(&params).with_context(|| format!("reading {}", params.display()))?.uid() == uid {
            continue;
        }
        engine::write(&mouse.device, &Params::pass_through())?;
        give(&directory, user.as_ref()).with_context(|| format!("handing over {}", directory.display()))?;
        moved = true;
    }
    if moved {
        info!("handed the mice to {}", user.as_ref().map_or("nobody", |user| user.name.as_str()));
        if let Some(user) = &user {
            start_service(user);
        }
    }
    Ok(())
}
