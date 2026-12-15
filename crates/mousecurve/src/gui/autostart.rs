//! The package enables the engine's systemd user service for every user, the
//! way PipeWire is enabled. Turning it off for one user masks the unit, which
//! overrides that default and also stops D-Bus activation from restarting it.

use std::process::{Command, Stdio};

const ENGINE_UNIT: &str = "mousecurved.service";

fn systemctl(arguments: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(arguments)
        .arg(ENGINE_UNIT)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// systemctl reports a unit enabled only by the package's vendor link as
/// "disabled", so only a mask (or a missing unit) counts as off.
pub fn is_enabled() -> bool {
    let Ok(output) =
        Command::new("systemctl").args(["--user", "is-enabled", ENGINE_UNIT]).stderr(Stdio::null()).output()
    else {
        return false;
    };
    let state = String::from_utf8_lossy(&output.stdout);
    !matches!(state.trim(), "" | "masked" | "masked-runtime" | "not-found")
}

pub fn set_enabled(enabled: bool) -> bool {
    if enabled { systemctl(&["unmask"]) && systemctl(&["start"]) } else { systemctl(&["mask", "--now"]) }
}
