//! The engine's systemd user service. The package enables it for every
//! user; turning it off for one user masks it, which overrides that default.

use std::process::{Command, Stdio};

const UNIT: &str = "mousecurve.service";

fn systemctl(arguments: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(arguments)
        .arg(UNIT)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// systemctl reports a unit enabled only by the package's vendor link as
/// "disabled", so only a mask (or a missing unit) counts as off.
pub fn starts_at_login() -> bool {
    let Ok(output) = Command::new("systemctl").args(["--user", "is-enabled", UNIT]).stderr(Stdio::null()).output()
    else {
        return false;
    };
    let state = String::from_utf8_lossy(&output.stdout);
    !matches!(state.trim(), "" | "masked" | "masked-runtime" | "not-found")
}

pub fn set_starts_at_login(enabled: bool) -> bool {
    if enabled { systemctl(&["unmask"]) && systemctl(&["start"]) } else { systemctl(&["mask", "--now"]) }
}

pub fn start() -> bool {
    systemctl(&["unmask"]) && systemctl(&["start"])
}
