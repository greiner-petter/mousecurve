use crate::config::MouseIdentity;
use crate::storage;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KnownMice {
    mice: BTreeSet<String>,
}

pub fn path() -> anyhow::Result<PathBuf> {
    let state = dirs::state_dir().context("neither XDG_STATE_HOME nor HOME is set")?;
    Ok(state.join("mousecurve").join("known-mice.toml"))
}

impl KnownMice {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let Some(text) = storage::read(path)? else { return Ok(Self::default()) };
        toml::from_str(&text).with_context(|| format!("{} has a problem", path.display()))
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        storage::write(path, &toml::to_string(self)?)
    }

    #[must_use = "tells whether the mouse is new"]
    pub fn add(&mut self, identity: &MouseIdentity) -> bool {
        self.mice.insert(identity.id())
    }
}
