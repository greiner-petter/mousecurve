use crate::connection::Connection;
use mousecurve_core::ipc::Status;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    Problem,
    NoAccess,
    Stopped,
}

impl State {
    pub fn of(status: Option<&Status>) -> Self {
        match status {
            None => State::Stopped,
            Some(status) if status.missing_access => State::NoAccess,
            Some(status) if !status.problem.is_empty() => State::Problem,
            Some(status) if !status.active => State::Off,
            Some(_) => State::On,
        }
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            State::On => "on",
            State::Off => "off",
            State::Problem => "problem",
            State::NoAccess => "no-access",
            State::Stopped => "stopped",
        })
    }
}

pub fn details(status: &Status) -> Vec<String> {
    let mut lines = Vec::new();
    if status.missing_access {
        lines.push("no access to the mice or /dev/uinput yet: restart, or run `sudo udevadm trigger`".to_owned());
    }
    if !status.problem.is_empty() {
        lines.push(format!("problem: {}", status.problem));
    }
    for mouse in &status.mice {
        let state = match (mouse.accelerated, mouse.held_elsewhere, status.active) {
            (true, _, true) => "accelerated",
            (true, _, false) => "passed through",
            (false, true, _) => "held by another program",
            (false, false, _) => "untouched",
        };
        lines.push(format!("{:04x}:{:04x}  {state:<24} {}", mouse.vendor, mouse.product, mouse.name));
    }
    lines
}

pub fn run(json: bool) -> anyhow::Result<()> {
    let status = Connection::open()?.status()?;
    if json {
        println!("{}", serde_json::to_string(&status)?);
        return Ok(());
    }
    println!("acceleration: {}", State::of(Some(&status)));
    for line in details(&status) {
        println!("{line}");
    }
    Ok(())
}
