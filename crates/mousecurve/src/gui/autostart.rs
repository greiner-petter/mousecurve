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

pub fn is_enabled() -> bool {
    systemctl(&["is-enabled", "--quiet"])
}

pub fn set_enabled(enabled: bool) -> bool {
    systemctl(&[if enabled { "enable" } else { "disable" }, "--now"])
}
