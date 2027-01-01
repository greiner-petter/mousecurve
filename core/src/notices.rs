use crate::status::{MouseState, MouseStatus, State, Status};
use crate::storage;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Notice {
    pub title: String,
    pub body: String,
    pub problem: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Condition {
    Enabled,
    Disabled,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Seen {
    model: String,
    condition: Condition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Shown {
    number: u32,
    problem: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Notices {
    problem: Option<String>,
    active: Option<bool>,
    profile: Option<String>,
    /// By device. The kernel numbers a device anew on every connection.
    /// None before the first run of a session, whose mice were there already.
    mice: Option<BTreeMap<String, Seen>>,
    desktop: Option<String>,
    /// The last notification about each mouse model, and under "" the last one about everything.
    shown: BTreeMap<String, Shown>,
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

fn mouse_text(condition: &Condition, connected: bool, status: &Status) -> String {
    let text = match (condition, &status.summary) {
        (Condition::Failed(_), _) if status.state != State::Unsupported => "Failed, details in mousecurve",
        (_, Some(problem)) if status.active != Some(true) => problem,
        // Whoever switched it just now knows why; on a later connection they may have forgotten.
        (Condition::Disabled, _) if connected => "Mouse disabled in mousecurve",
        (Condition::Disabled, _) => "Acceleration disabled",
        _ if status.active != Some(true) => "Acceleration off in mousecurve",
        _ if status.flat => "Curve off in mousecurve",
        _ => match &status.profile {
            Some(profile) if status.profiles.len() > 1 => return format!("Acceleration enabled ({profile})"),
            _ => "Acceleration enabled",
        },
    };
    text.to_owned()
}

fn problem_text(status: &Status) -> &'static str {
    match (status.state, status.active) {
        (State::Unsupported, _) => "Acceleration can not work",
        (_, Some(true)) => "Your last curve stays on",
        (_, Some(false)) => "Acceleration is off",
        (_, None) => "Details in mousecurve",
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

    /// Notification numbers mean nothing to another notification server, or after it restarted.
    pub fn use_desktop(&mut self, desktop: Option<String>) {
        if self.desktop != desktop {
            self.shown.clear();
            self.desktop = desktop;
        }
    }

    /// Takes the numbers of those that the new one makes outdated.
    fn outdated(&mut self, about: &str) -> Vec<u32> {
        let mut outdated = Vec::new();
        self.shown.retain(|model, shown| {
            let stays = model != about && (!about.is_empty() || shown.problem);
            if !stays {
                outdated.push(shown.number);
            }
            stays
        });
        outdated
    }

    /// `show` gets a notice and the numbers of the notifications to close for it, and returns its number.
    pub fn show_new(
        &mut self,
        status: &Status,
        mut show: impl FnMut(&Notice, &[u32]) -> anyhow::Result<u32>,
    ) -> anyhow::Result<()> {
        if status.state == State::NoAccess {
            return Ok(());
        }
        let mut show = |notices: &mut Self, about: &str, title: &str, body: String, problem: bool| {
            let outdated = notices.outdated(about);
            let number = show(&Notice { title: title.to_owned(), body, problem }, &outdated)?;
            notices.shown.insert(about.to_owned(), Shown { number, problem });
            anyhow::Ok(())
        };
        let problem = status.summary.clone();
        let new_problem = problem.is_some() && self.problem != problem;
        let solved = self.problem.is_some() && problem.is_none();
        let quiet = self.mice.is_none() || solved || new_problem;
        self.mice.get_or_insert_default().retain(|device, _| status.mice.iter().any(|m| m.mouse.device == *device));

        if new_problem && let Some(title) = &problem {
            show(self, "", title, problem_text(status).to_owned(), true)?;
        }
        if problem.is_none()
            && let Some(active) = status.active
        {
            let state = if active { "acceleration on" } else { "acceleration off" };
            let flat = active && status.flat;
            let switched = solved || self.active.is_some_and(|before| before != active);
            let other = |before: &String| status.profile.as_ref() != Some(before) && status.profiles.contains(before);
            let text = match &status.profile {
                Some(profile) if self.profile.as_ref().is_some_and(other) => {
                    Some(format!("Profile {profile}, {}", if flat { "curve off" } else { state }))
                }
                _ if switched && flat => Some("Acceleration on, curve off".to_owned()),
                _ if switched => Some(state.replacen('a', "A", 1)),
                _ => None,
            };
            if let Some(text) = text {
                show(self, "", "mousecurve", text, false)?;
            }
            self.active = Some(active);
            self.profile.clone_from(&status.profile);
        }
        self.problem.clone_from(&problem);

        // Without HID-BPF every mouse fails, all for that one reason.
        let failed =
            |condition: &Condition| matches!(condition, Condition::Failed(_)) && status.state != State::Unsupported;
        let mice = status.mice.iter().map(|entry| (entry, condition(entry)));
        let (silent, others): (Vec<_>, Vec<_>) = mice.partition(|(_, condition)| quiet && !failed(condition));
        for (entry, condition) in silent {
            self.remember(entry, condition);
        }
        for (entry, condition) in others {
            let model = entry.mouse.identity.id();
            // One mouse can be several devices.
            let known: Vec<_> = self.mice.iter().flatten().filter(|(_, seen)| seen.model == model).collect();
            let told = known.iter().any(|(device, seen)| {
                seen.condition == condition || **device != entry.mouse.device && failed(&seen.condition)
            });
            let connected = known.is_empty();
            if !told && (failed(&condition) || problem.is_none() || connected) {
                let text = mouse_text(&condition, connected, status);
                show(self, &model, &entry.mouse.identity.title(), text, failed(&condition))?;
            }
            self.remember(entry, condition);
        }
        Ok(())
    }

    fn remember(&mut self, entry: &MouseStatus, condition: Condition) {
        let seen = Seen { model: entry.mouse.identity.id(), condition };
        self.mice.get_or_insert_default().insert(entry.mouse.device.clone(), seen);
    }
}
