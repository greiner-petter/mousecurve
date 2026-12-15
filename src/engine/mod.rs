//! The background part: takes over every mouse, runs its motion through the
//! active profile and emits the result from a virtual twin device.

mod discovery;
mod mouse;
mod poller;
mod server;
mod twin;
mod watcher;

use anyhow::Context;
use discovery::{Change, Monitor};
use log::{error, info, warn};
use mouse::{Mouse, Opened};
use mousecurve::accel::Profile;
use mousecurve::config::{self, Paths, Settings};
use mousecurve::ipc::{self, Message, Status};
use poller::Poller;
use server::Server;
use std::collections::HashMap;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;
use std::time::{Duration, Instant};
use watcher::Watcher;

const SPEED_INTERVAL: Duration = Duration::from_micros(16_667);

const MONITOR_TOKEN: u64 = 0;
const WATCHER_TOKEN: u64 = 1;
const SERVER_TOKEN: u64 = 2;
const SIGNAL_TOKEN: u64 = 3;
const FIRST_MOUSE_TOKEN: u64 = 16;

pub fn run() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let paths = Paths::locate()?;
    config::prepare(&paths)?;
    info!("following {}", paths.directory.display());
    let socket = ipc::socket_path().context("XDG_RUNTIME_DIR is not set")?;
    let mut engine = Engine {
        poller: Poller::new()?,
        monitor: Monitor::new().context("watching for mice")?,
        watcher: Watcher::new(&[&paths.directory, &paths.profiles]).context("watching the settings")?,
        server: Server::bind(socket).context("opening the socket for windows")?,
        signals: termination_signals()?,
        paths,
        settings: Settings::default(),
        profile: Profile::default(),
        problem: String::new(),
        status: Status::default(),
        mice: HashMap::new(),
        next_token: FIRST_MOUSE_TOKEN,
        last_speed: Instant::now(),
    };
    engine.run().context("the input loop stopped")
}

/// SIGTERM and SIGINT as a readable file, so stopping the service lets go of
/// the mice through the normal drop path.
fn termination_signals() -> io::Result<OwnedFd> {
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        if libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = libc::signalfd(-1, &set, libc::SFD_CLOEXEC);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedFd::from_raw_fd(fd))
    }
}

struct Engine {
    poller: Poller,
    monitor: Monitor,
    watcher: Watcher,
    server: Server,
    signals: OwnedFd,
    paths: Paths,
    settings: Settings,
    profile: Profile,
    problem: String,
    status: Status,
    mice: HashMap<u64, Box<Mouse>>,
    next_token: u64,
    last_speed: Instant,
}

impl Engine {
    fn run(&mut self) -> io::Result<()> {
        self.poller.add(self.monitor.as_raw_fd(), MONITOR_TOKEN)?;
        self.poller.add(self.watcher.as_raw_fd(), WATCHER_TOKEN)?;
        self.poller.add(self.server.as_raw_fd(), SERVER_TOKEN)?;
        self.poller.add(self.signals.as_raw_fd(), SIGNAL_TOKEN)?;
        self.reload();
        for node in discovery::present_mice()? {
            self.add(&node);
        }
        self.publish();
        let mut ready = Vec::new();
        loop {
            self.poller.wait(&mut ready)?;
            for &token in &ready {
                match token {
                    MONITOR_TOKEN => self.handle_changes(),
                    WATCHER_TOKEN => {
                        self.watcher.drain();
                        self.reload();
                    }
                    SERVER_TOKEN => self.server.accept(&Message::Status(self.status.clone())),
                    SIGNAL_TOKEN => {
                        info!("stopping");
                        return Ok(());
                    }
                    token => self.pump(token),
                }
            }
        }
    }

    fn handle_changes(&mut self) {
        for change in self.monitor.changes() {
            match change {
                Change::Added(node) => self.add(&node),
                Change::Removed(node) => self.remove_node(&node),
            }
        }
        self.publish();
    }

    fn pump(&mut self, token: u64) {
        let Some(mouse) = self.mice.get_mut(&token) else { return };
        let mut latest = None;
        let result = mouse.pump(|motion| latest = Some(motion.input_speed));
        if let Err(error) = result {
            info!("lost {}: {error}", mouse.node().display());
            self.remove(token);
            self.publish();
            return;
        }
        if let Some(speed) = latest
            && self.server.has_clients()
            && self.last_speed.elapsed() >= SPEED_INTERVAL
        {
            self.last_speed = Instant::now();
            self.server.broadcast(&Message::Speed(speed));
        }
    }

    fn add(&mut self, node: &Path) {
        if self.mice.values().any(|mouse| mouse.node() == node) {
            return;
        }
        let mut mouse = match Mouse::open(node) {
            Ok(Opened::Mouse(mouse)) => mouse,
            Ok(Opened::Ignored) => return,
            Err(error) => {
                warn!("could not open {}: {error}", node.display());
                return;
            }
        };
        let token = self.next_token;
        self.next_token += 1;
        if let Err(error) = self.poller.add(mouse.as_raw_fd(), token) {
            warn!("could not watch {}: {error}", node.display());
            return;
        }
        self.configure(&mut mouse);
        info!("added {} ({})", node.display(), mouse.info().name);
        self.mice.insert(token, mouse);
    }

    /// Follows the files. A broken file keeps the previous settings in
    /// place and is reported to open windows.
    fn reload(&mut self) {
        self.problem = match config::load_active(&self.paths) {
            Ok((settings, profile)) => {
                if settings != self.settings || profile != self.profile {
                    info!("applying profile \"{}\"", profile.name);
                    self.settings = settings;
                    self.profile = profile;
                    self.configure_all();
                }
                String::new()
            }
            Err(error) => {
                let problem = format!("{error:#}");
                warn!("keeping the previous settings: {problem}");
                problem
            }
        };
        self.publish();
    }

    fn configure(&self, mouse: &mut Mouse) {
        if let Err(error) = mouse.configure(&self.settings, &self.profile) {
            warn!("could not take over {}: {error}", mouse.node().display());
        }
    }

    fn configure_all(&mut self) {
        let mut mice = std::mem::take(&mut self.mice);
        for mouse in mice.values_mut() {
            self.configure(mouse);
        }
        self.mice = mice;
    }

    fn remove_node(&mut self, node: &Path) {
        let tokens: Vec<u64> =
            self.mice.iter().filter(|(_, mouse)| mouse.node() == node).map(|(token, _)| *token).collect();
        for token in tokens {
            info!("removed {}", node.display());
            self.remove(token);
        }
    }

    fn remove(&mut self, token: u64) {
        if let Some(mouse) = self.mice.remove(&token)
            && let Err(error) = self.poller.remove(mouse.as_raw_fd())
        {
            error!("could not stop watching {}: {error}", mouse.node().display());
        }
    }

    /// Tells open windows what changed, if anything did.
    fn publish(&mut self) {
        let mut mice: Vec<ipc::Mouse> = self.mice.values().map(|mouse| mouse.info()).collect();
        mice.sort_by(|a, b| a.name.cmp(&b.name));
        let status = Status { profile: self.profile.name.clone(), problem: self.problem.clone(), mice };
        if status != self.status {
            self.status = status;
            self.server.broadcast(&Message::Status(self.status.clone()));
        }
    }
}
