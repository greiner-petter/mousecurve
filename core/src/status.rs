use crate::config::{self, BadFile, Config};
use crate::engine::{self, Applied, Mouse, MouseId, NotAtSeat};
use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    On,
    Off,
    Problem,
    Failed,
    NoAccess,
    NoMice,
    Unsupported,
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MouseState {
    Accelerated,
    PassedThrough,
    Disabled,
    Failed,
}

impl fmt::Display for MouseState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize(f)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MouseStatus {
    #[serde(flatten)]
    pub mouse: Mouse,
    pub state: MouseState,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    pub state: State,
    /// None if the engine does not answer.
    pub active: Option<bool>,
    /// None if the settings file does not load.
    pub profile: Option<String>,
    pub mice: Vec<MouseStatus>,
    pub problem: Option<String>,
    /// The problem in a few words, if it stops every mouse and the user can do something about it.
    #[serde(skip)]
    pub summary: Option<String>,
    #[serde(skip)]
    pub profiles: Vec<String>,
    /// The profile in use has no curve, so there is nothing to accelerate with.
    #[serde(skip)]
    pub flat: bool,
}

fn summarize(error: &anyhow::Error) -> String {
    match error.downcast_ref::<BadFile>().and_then(|BadFile(file)| file.file_name()) {
        Some(file) => format!("Mistake in {}", file.display()),
        None => "Settings can not be read".to_owned(),
    }
}

impl Status {
    pub fn read() -> Self {
        let mice = engine::mice();
        let supported = mice.iter().any(Mouse::works) || engine::supported();
        let config = config::folder().and_then(|folder| Config::load(&folder));
        Self::new(config, mice, engine::applied(), supported)
    }

    pub fn new(
        config: anyhow::Result<Config>,
        mice: Vec<Mouse>,
        applied: anyhow::Result<Applied>,
        supported: bool,
    ) -> Self {
        let mut summary = None;
        let (config, config_problem) = match config {
            Ok(config) => (config, None),
            Err(error) => {
                summary = Some(summarize(&error));
                (Config::default(), Some(format!("{error:#}")))
            }
        };
        let profile = config_problem.is_none().then(|| config.profiles.name().to_owned());
        let profiles = config.profiles.iter().map(|(name, _)| name.to_owned()).collect();
        let flat = profile.is_some() && !config.profiles.current().has_curve();
        let active = applied.as_ref().ok().map(|applied| applied.active);
        let expected = Applied::from(&config);
        let (state, problem) = if config_problem.is_some() {
            (State::Problem, config_problem)
        } else if !supported {
            summary = Some("This kernel lacks HID-BPF".to_owned());
            let problem = "This kernel lacks HID-BPF; mousecurve needs Linux 6.11 or newer";
            (State::Unsupported, Some(problem.to_owned()))
        } else if mice.is_empty() {
            (State::NoMice, Some("No mouse has mousecurve attached yet; reconnect your mouse".to_owned()))
        } else if !mice.iter().any(Mouse::works) {
            (State::Failed, Some("mousecurve could not be attached to any connected mouse".to_owned()))
        } else if let Err(error) = &applied {
            let state = if error.is::<NotAtSeat>() {
                State::NoAccess
            } else {
                summary = Some("The engine does not answer".to_owned());
                State::Problem
            };
            (state, Some(format!("Can not reach your mice: {error:#}")))
        } else {
            (if active == Some(true) { State::On } else { State::Off }, None)
        };
        let applied = applied.unwrap_or(expected);
        let mice = mice
            .into_iter()
            .map(|mouse| {
                let enabled = !applied.disabled.contains(&MouseId::from(&mouse.identity));
                let state = match (mouse.works(), enabled, applied.active) {
                    (false, ..) => MouseState::Failed,
                    (true, false, _) => MouseState::Disabled,
                    (true, true, false) => MouseState::PassedThrough,
                    (true, true, true) => MouseState::Accelerated,
                };
                MouseStatus { mouse, state }
            })
            .collect();
        Self { state, active, profile, mice, problem, summary, profiles, flat }
    }

    pub fn reachable(&self) -> bool {
        matches!(self.state, State::On | State::Off)
    }
}
