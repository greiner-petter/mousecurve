use mousecurve_core::config::{self, Config};
use mousecurve_core::engine::{self, Mouse};
use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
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
        f.write_str(match self {
            State::On => "on",
            State::Off => "off",
            State::Problem => "problem",
            State::NoAccess => "no-access",
            State::NoMice => "no-mice",
            State::Unsupported => "unsupported",
        })
    }
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Status {
    pub state: State,
    pub active: bool,
    pub mice: Vec<Mouse>,
    pub problem: String,
    pub ignored: Vec<&'static str>,
    #[serde(skip)]
    config: Config,
}

impl Status {
    pub fn read() -> Self {
        let mice = engine::attached();
        let (config, problem) = match config::path().and_then(|path| Config::load(&path)) {
            Ok(config) => (config, String::new()),
            Err(error) => (Config::default(), format!("{error:#}")),
        };
        let access = mice.first().map(|mouse| engine::reachable(&mouse.device));
        let (state, problem) = match access {
            _ if !problem.is_empty() => (State::Problem, problem),
            Some(Err(error)) => (State::NoAccess, format!("{error:#}")),
            None if engine::supported() => (State::NoMice, String::new()),
            None => (State::Unsupported, String::new()),
            Some(Ok(())) if config.active => (State::On, String::new()),
            Some(Ok(())) => (State::Off, String::new()),
        };
        Self { state, active: config.active, mice, problem, ignored: engine::unsupported(&config.curve), config }
    }

    pub fn details(&self) -> Vec<String> {
        let mut lines = Vec::new();
        match self.state {
            State::Problem => lines.push(format!("problem: {}", self.problem)),
            State::NoAccess => lines.push(format!("can not reach the engine: {}", self.problem)),
            State::NoMice => lines.push(
                "no mouse has the engine attached: reconnect it, or run \
                 `sudo /usr/lib/mousecurve/mousecurve-engine attach-all`"
                    .to_owned(),
            ),
            State::Unsupported => {
                lines.push("this kernel lacks HID-BPF: mousecurve needs Linux 6.11 or newer".to_owned())
            }
            State::On | State::Off => {}
        }
        for feature in &self.ignored {
            lines.push(format!("the kernel engine ignores {feature}"));
        }
        for mouse in &self.mice {
            let enabled = self.config.mouse(&mouse.identity).is_none_or(|settings| settings.enabled);
            let state = match (enabled, self.active) {
                (false, _) => "switched off",
                (true, false) => "passed through",
                (true, true) => "accelerated",
            };
            let identity = &mouse.identity;
            lines.push(format!("{:04x}:{:04x}  {state:<16} {}", identity.vendor, identity.product, identity.name));
        }
        lines
    }
}

pub fn run(json: bool) -> anyhow::Result<()> {
    let status = Status::read();
    if json {
        println!("{}", serde_json::to_string(&status)?);
        return Ok(());
    }
    println!("acceleration: {}", status.state);
    for line in status.details() {
        println!("{line}");
    }
    Ok(())
}
