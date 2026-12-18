use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn socket_path() -> anyhow::Result<PathBuf> {
    Ok(dirs::runtime_dir().context("XDG_RUNTIME_DIR is not set")?.join("mousecurve.sock"))
}

pub const STEP_ASIDE: &str = "step_aside\n";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Message {
    Status(Status),
    Speed(f64),
    SteppedAside,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub problem: String,
    #[serde(default)]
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
    pub virtual_node: String,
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
