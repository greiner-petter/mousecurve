use crate::config::{self, Config};
use crate::engine::{self, Mouse, NotAtSeat};
use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    On,
    Off,
    Problem,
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
    SwitchedOff,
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
    pub active: bool,
    /// None if the settings file does not load.
    pub profile: Option<String>,
    pub mice: Vec<MouseStatus>,
    pub problem: Option<String>,
}

impl Status {
    pub fn read() -> Self {
        let mice = engine::mice();
        let supported = mice.iter().any(Mouse::works) || engine::supported();
        let config = config::path().and_then(|path| Config::load(&path));
        Self::new(config, mice, engine::reachable(), supported)
    }

    pub fn new(
        config: anyhow::Result<Config>,
        mice: Vec<Mouse>,
        reachable: anyhow::Result<()>,
        supported: bool,
    ) -> Self {
        let (config, config_problem) = match config {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(format!("{error:#}"))),
        };
        let profile = config_problem.is_none().then(|| config.profiles.name().to_owned());
        let (state, problem) = if config_problem.is_some() {
            (State::Problem, config_problem)
        } else if !supported {
            let problem = "This kernel lacks HID-BPF; mousecurve needs Linux 6.11 or newer";
            (State::Unsupported, Some(problem.to_owned()))
        } else if mice.is_empty() {
            (State::NoMice, Some("No mouse has mousecurve attached yet; reconnect your mouse".to_owned()))
        } else if !mice.iter().any(Mouse::works) {
            (State::Problem, Some("mousecurve could not be attached to any connected mouse".to_owned()))
        } else if let Err(error) = reachable {
            let state = if error.is::<NotAtSeat>() { State::NoAccess } else { State::Problem };
            (state, Some(format!("Can not reach your mice: {error:#}")))
        } else {
            (if config.active { State::On } else { State::Off }, None)
        };
        let mice = mice
            .into_iter()
            .map(|mouse| {
                let enabled = config.mouse(&mouse.identity).is_none_or(|settings| settings.enabled);
                let state = match (mouse.works(), enabled, config.active) {
                    (false, ..) => MouseState::Failed,
                    (true, false, _) => MouseState::SwitchedOff,
                    (true, true, false) => MouseState::PassedThrough,
                    (true, true, true) => MouseState::Accelerated,
                };
                MouseStatus { mouse, state }
            })
            .collect();
        Self { state, active: config.active, profile, mice, problem }
    }

    pub fn reachable(&self) -> bool {
        matches!(self.state, State::On | State::Off)
    }
}
