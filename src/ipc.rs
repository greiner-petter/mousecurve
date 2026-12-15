//! What the engine tells an open window, one JSON object per line on a Unix
//! socket in the user's runtime directory. Nothing flows the other way:
//! the window changes settings by writing files.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|directory| directory.join("mousecurve.sock"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Message {
    Status(Status),
    /// The latest input speed in counts per millisecond, sent at most about
    /// sixty times a second while the mouse moves.
    Speed(f64),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// The profile the engine is applying.
    pub profile: String,
    /// Why the engine ignores the files on disk, empty when it does not.
    pub problem: String,
    pub mice: Vec<Mouse>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mouse {
    pub vendor: u16,
    pub product: u16,
    pub name: String,
    /// Whether the engine has taken the mouse over.
    pub accelerated: bool,
    /// The event node of the engine's stand-in device, like `event21`.
    pub virtual_node: String,
}

impl Message {
    pub fn to_line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_default();
        line.push('\n');
        line
    }
}
