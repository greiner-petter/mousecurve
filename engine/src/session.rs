use log::warn;
use nix::libc;
use nix::unistd::{Uid, User};
use std::ffi::{CStr, c_char, c_int};
use std::os::unix::process::CommandExt;
use std::process::Command;

const SEAT: &CStr = c"seat0";
// systemd's default SYSTEM_UID_MAX is 999; logind reports greeters like gdm as the active user too.
const FIRST_REGULAR_UID: u32 = 1000;

#[link(name = "systemd")]
unsafe extern "C" {
    fn sd_seat_get_active(seat: *const c_char, session: *mut *mut c_char, uid: *mut libc::uid_t) -> c_int;
}

/// None at the login screen.
pub fn seat_user() -> Option<User> {
    let mut uid: libc::uid_t = 0;
    // SAFETY: SEAT is a valid C string, sd_seat_get_active accepts a null session, and it writes one uid_t through
    // uid, which outlives the call.
    let result = unsafe { sd_seat_get_active(SEAT.as_ptr(), std::ptr::null_mut(), &mut uid) };
    if result < 0 || uid < FIRST_REGULAR_UID {
        return None;
    }
    User::from_uid(Uid::from_raw(uid)).ok().flatten()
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
