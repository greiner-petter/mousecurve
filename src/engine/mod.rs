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
use server::{Request, Server};
use std::collections::HashMap;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use watcher::Watcher;

const SPEED_INTERVAL: Duration = Duration::from_micros(16_667);

const MONITOR_TOKEN: u64 = 0;
const WATCHER_TOKEN: u64 = 1;
const SERVER_TOKEN: u64 = 2;
const SIGNAL_TOKEN: u64 = 3;
const SUCCESSOR_TOKEN: u64 = 4;
/// Mice and windows share the tokens from here up.
const FIRST_TOKEN: u64 = 16;

/// How long to wait for a successor's socket to go away after it stopped.
const REBIND_ATTEMPTS: u32 = 40;
const REBIND_INTERVAL: Duration = Duration::from_millis(50);

pub fn run() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let paths = Paths::locate()?;
    config::prepare(&paths)?;
    info!("following {}", paths.directory.display());
    let socket = ipc::socket_path().context("XDG_RUNTIME_DIR is not set")?;
    let (server, predecessor) = match Server::bind(&socket).context("opening the socket for windows")? {
        Some(server) => (server, None),
        None => {
            info!("asking the running engine to step aside");
            let predecessor = server::ask_to_step_aside(&socket).context("taking over from the running engine")?;
            let server = Server::bind(&socket)?.context("the running engine kept its socket")?;
            (server, Some(predecessor))
        }
    };
    let mut engine = Engine {
        poller: Poller::new()?,
        monitor: Monitor::new().context("watching for mice")?,
        watcher: Watcher::new(&[&paths.directory, &paths.profiles]).context("watching the settings")?,
        server: Some(server),
        socket,
        _predecessor: predecessor,
        successor: None,
        signals: termination_signals()?,
        paths,
        settings: Settings::default(),
        profile: Profile::default(),
        problem: String::new(),
        status: Status::default(),
        mice: HashMap::new(),
        next_token: FIRST_TOKEN,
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
    /// None while a newer engine has the mice.
    server: Option<Server>,
    socket: PathBuf,
    /// The engine this one took over from. It takes the mice back once this
    /// connection closes, which happens however this process ends.
    _predecessor: Option<UnixStream>,
    /// The newer engine this one stepped aside for, while it runs.
    successor: Option<UnixStream>,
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
        if let Some(server) = &self.server {
            self.poller.add(server.as_raw_fd(), SERVER_TOKEN)?;
        }
        self.poller.add(self.signals.as_raw_fd(), SIGNAL_TOKEN)?;
        self.reload();
        self.add_present_mice()?;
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
                    SERVER_TOKEN => self.accept(),
                    SIGNAL_TOKEN => {
                        info!("stopping");
                        return Ok(());
                    }
                    SUCCESSOR_TOKEN => self.resume()?,
                    token if self.server.as_ref().is_some_and(|server| server.owns(token)) => self.read(token)?,
                    token => self.pump(token),
                }
            }
        }
    }

    fn add_present_mice(&mut self) -> io::Result<()> {
        for node in discovery::present_mice()? {
            self.add(&node);
        }
        self.publish();
        Ok(())
    }

    fn accept(&mut self) {
        let Some(server) = &mut self.server else { return };
        let next_token = &mut self.next_token;
        let accepted = server.accept(&Message::Status(self.status.clone()), || {
            *next_token += 1;
            *next_token - 1
        });
        for (token, fd) in accepted {
            if let Err(error) = self.poller.add(fd, token) {
                warn!("could not watch a window: {error}");
            }
        }
    }

    fn read(&mut self, token: u64) -> io::Result<()> {
        let Some(server) = &mut self.server else { return Ok(()) };
        match server.read(token) {
            Request::None => Ok(()),
            Request::StepAside(successor) => self.step_aside(successor),
        }
    }

    /// Lets go of every mouse and the socket for a newer engine, until it stops.
    fn step_aside(&mut self, mut successor: UnixStream) -> io::Result<()> {
        info!("stepping aside for a newer engine");
        for token in self.mice.keys().copied().collect::<Vec<_>>() {
            self.remove(token);
        }
        // Dropping the server closes every window; they find the new engine.
        self.server = None;
        self.status = Status::default();
        std::io::Write::write_all(&mut successor, Message::SteppedAside.to_line().as_bytes())?;
        // It was watched as a window until now.
        self.poller.remove(successor.as_raw_fd())?;
        self.poller.add(successor.as_raw_fd(), SUCCESSOR_TOKEN)?;
        self.successor = Some(successor);
        Ok(())
    }

    /// Takes the mice back once the newer engine stopped.
    fn resume(&mut self) -> io::Result<()> {
        if let Some(successor) = self.successor.take() {
            self.poller.remove(successor.as_raw_fd())?;
        }
        let mut attempts = 0;
        let server = loop {
            match Server::bind(&self.socket)? {
                Some(server) => break server,
                None if attempts < REBIND_ATTEMPTS => {
                    attempts += 1;
                    std::thread::sleep(REBIND_INTERVAL);
                }
                None => return Err(io::Error::other("another engine took the socket")),
            }
        };
        self.poller.add(server.as_raw_fd(), SERVER_TOKEN)?;
        self.server = Some(server);
        info!("taking the mice back");
        self.add_present_mice()
    }

    fn handle_changes(&mut self) {
        if self.successor.is_some() {
            drop(self.monitor.changes());
            return;
        }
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
            && let Some(server) = &mut self.server
            && server.has_clients()
            && self.last_speed.elapsed() >= SPEED_INTERVAL
        {
            self.last_speed = Instant::now();
            server.broadcast(&Message::Speed(speed));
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
            if let Some(server) = &mut self.server {
                server.broadcast(&Message::Status(self.status.clone()));
            }
        }
    }
}
