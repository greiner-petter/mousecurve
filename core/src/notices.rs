use crate::status::{MouseState, MouseStatus, State, Status};
use crate::storage;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Notice {
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Condition {
    Enabled,
    Disabled,
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Notices {
    problem: Option<String>,
    active: Option<bool>,
    /// By device. The kernel numbers a device anew on every connection.
    /// None before the first run of a session, whose mice were there already.
    mice: Option<BTreeMap<String, Condition>>,
}

/// Device numbers start over with every boot, so this must not outlive it.
pub fn path() -> anyhow::Result<PathBuf> {
    let runtime = dirs::runtime_dir().context("XDG_RUNTIME_DIR is not set")?;
    Ok(runtime.join("mousecurve").join("notices.json"))
}

fn condition(entry: &MouseStatus) -> Condition {
    match (&entry.mouse.problem, entry.state) {
        (Some(problem), _) => Condition::Failed(problem.clone()),
        (None, MouseState::Disabled) => Condition::Disabled,
        (None, _) => Condition::Enabled,
    }
}

impl Condition {
    fn text(&self, connected: bool, active: bool) -> String {
        match self {
            Condition::Enabled if active => "Acceleration enabled".to_owned(),
            Condition::Enabled => "Acceleration off in mousecurve".to_owned(),
            // Whoever switched it just now knows why; on a later connection they may have forgotten.
            Condition::Disabled if connected => "Mouse disabled in mousecurve".to_owned(),
            Condition::Disabled => "Acceleration disabled".to_owned(),
            Condition::Failed(_) => "Failed, see mousecurvectl status".to_owned(),
        }
    }
}

impl Notices {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = storage::read(path)?.unwrap_or_default();
        // An update can leave the file of another version here; that starts over like a new session.
        Ok(serde_json::from_str(&text).unwrap_or_default())
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        storage::write(path, &serde_json::to_string(self)?)
    }

    pub fn show_new(
        &mut self,
        status: &Status,
        mut show: impl FnMut(&Notice) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        if status.state == State::NoAccess {
            return Ok(());
        }
        let problem = status.summary.clone();
        let solved = self.problem.is_some() && problem.is_none();
        let quiet = self.mice.is_none() || solved;
        let seen = self.mice.get_or_insert_default();
        seen.retain(|device, _| status.mice.iter().any(|entry| entry.mouse.device == *device));
        let mut changed = Vec::new();
        for entry in &status.mice {
            let (device, now) = (&entry.mouse.device, condition(entry));
            let worth_showing = match now {
                // Without HID-BPF every mouse fails, all for that one reason.
                Condition::Failed(_) => status.state != State::Unsupported,
                // A problem also turns acceleration off, which would only distract from it.
                _ if problem.is_some() || status.active.is_none() => continue,
                _ => !quiet,
            };
            if !worth_showing {
                seen.insert(device.clone(), now);
            } else if seen.get(device) != Some(&now) {
                changed.push((entry, now));
            }
        }

        let general = |body: &str| Notice { title: "mousecurve".to_owned(), body: body.to_owned() };
        if let Some(body) = &problem
            && self.problem != problem
        {
            show(&general(body))?;
        }
        if problem.is_none()
            && let Some(active) = status.active
        {
            if solved || self.active.is_some_and(|before| before != active) {
                show(&general(if active { "Acceleration on" } else { "Acceleration off" }))?;
            }
            self.active = Some(active);
        }
        self.problem = problem;
        for (entry, now) in changed {
            let body = now.text(!seen.contains_key(&entry.mouse.device), status.active.unwrap_or_default());
            show(&Notice { title: entry.mouse.identity.name.clone(), body })?;
            seen.insert(entry.mouse.device.clone(), now);
        }
        Ok(())
    }
}
