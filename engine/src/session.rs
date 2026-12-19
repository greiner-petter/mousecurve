use log::warn;
use nix::libc;
use nix::unistd::{Uid, User};
use std::ffi::{CString, c_char, c_int};
use std::os::unix::process::CommandExt;
use std::process::Command;

const DEFAULT_SEAT: &str = "seat0";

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

/// The user's own service applies their curve, so their settings path and permissions hold.
pub fn apply_for_active_user() {
    let seat = std::env::var("ID_SEAT").unwrap_or_else(|_| DEFAULT_SEAT.to_owned());
    let Some(user) = active_user(&seat) else { return };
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
