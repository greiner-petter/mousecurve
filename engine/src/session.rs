use anyhow::{Context, bail};
use log::warn;
use mousecurve_core::config::{Config, MouseIdentity};
use mousecurve_core::engine::Params;
use nix::libc;
use nix::unistd::{Uid, User};
use std::ffi::{CString, c_char, c_int};
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

const DEFAULT_SEAT: &str = "seat0";
const CONFIG: &str = ".config/mousecurve/config.toml";
const MAX_CONFIG_BYTES: u64 = 1 << 20;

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

/// Read as the user, so a symlink in their home can't make root read files they couldn't.
fn read_config(user: &User) -> anyhow::Result<Config> {
    let path = user.dir.join(CONFIG);
    let output = Command::new(std::env::current_exe()?)
        .arg("read-config")
        .arg(&path)
        .env_clear()
        .uid(user.uid.as_raw())
        .gid(user.gid.as_raw())
        .output()
        .context("starting the config reader")?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim_end());
    }
    Config::parse(std::str::from_utf8(&output.stdout)?).with_context(|| format!("{} has a problem", path.display()))
}

pub fn print_config(path: &Path) -> anyhow::Result<()> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
    };
    io::copy(&mut file.take(MAX_CONFIG_BYTES), &mut io::stdout())?;
    Ok(())
}

/// The curve of whoever sits at the mouse's seat; nobody logged in means pass-through.
pub fn params(identity: &MouseIdentity) -> Params {
    let seat = std::env::var("ID_SEAT").unwrap_or_else(|_| DEFAULT_SEAT.to_owned());
    let Some(user) = active_user(&seat) else { return Params::pass_through() };
    match read_config(&user) {
        Ok(config) => Params::for_mouse(&config, identity),
        Err(error) => {
            warn!("passing {} through: {error:#}", user.name);
            Params::pass_through()
        }
    }
}
