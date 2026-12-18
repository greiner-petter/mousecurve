#[cfg(test)]
mod tests {
    mod ipc;
}

use anyhow::Context;
use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;
use std::path::PathBuf;

const REQUESTS: [(Request, &str); 2] = [(Request::StepAside, "step_aside"), (Request::Speed, "speed")];

pub fn socket_path() -> anyhow::Result<PathBuf> {
    Ok(dirs::runtime_dir().context("XDG_RUNTIME_DIR is not set")?.join("mousecurve.sock"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Message {
    Status(Status),
    Speed(f64),
    SteppedAside,
}

#[derive(Clone, Debug, PartialEq, SmartDefault, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    #[default(true)]
    pub active: bool,
    pub problem: String,
    pub missing_access: bool,
    pub mice: Vec<Mouse>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mouse {
    pub vendor: u16,
    pub product: u16,
    pub name: String,
    pub accelerated: bool,
    #[serde(default)]
    pub held_elsewhere: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    StepAside,
    Speed,
}

impl Message {
    pub fn from_line(line: &str) -> serde_json::Result<Self> {
        serde_json::from_str(line)
    }

    pub fn to_line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_default();
        line.push('\n');
        line
    }
}

impl Request {
    pub fn from_line(line: &str) -> Option<Self> {
        REQUESTS.iter().find(|(_, name)| *name == line.trim_end()).map(|&(request, _)| request)
    }

    pub fn to_line(self) -> String {
        let name = REQUESTS.iter().find(|(request, _)| *request == self).map_or("", |(_, name)| name);
        format!("{name}\n")
    }
}
