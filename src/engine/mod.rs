//! The background part: takes over every mouse, runs its motion through the
//! curve and emits the result from a virtual twin device.

mod discovery;
mod mouse;
mod server;
mod twin;

use crate::config::{self, Config};
use crate::ipc::{self, Message, Status};
use anyhow::Context;
use discovery::{Change, Monitor};
use log::{error, info, warn};
use mouse::{Mouse, Opened};
use nix::errno::Errno;
use nix::sys::epoll::{Epoll, EpollCreateFlags, EpollEvent, EpollFlags, EpollTimeout};
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};
use nix::sys::signal::{SigSet, Signal};
use nix::sys::signalfd::{SfdFlags, SignalFd};
use server::{Request, Server};
use std::collections::HashMap;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
    let path = config::path()?;
    let directory = path.parent().context("the config file has no folder")?;
    std::fs::create_dir_all(directory).with_context(|| format!("creating {}", directory.display()))?;
    info!("following {}", path.display());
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
        epoll: Epoll::new(EpollCreateFlags::EPOLL_CLOEXEC)?,
        monitor: Monitor::new().context("watching for mice")?,
        watcher: watch_directory(directory).context("watching the settings")?,
        server: Some(server),
        socket,
        _predecessor: predecessor,
        successor: None,
        signals: termination_signals()?,
        path,
        config: Config::default(),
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
fn termination_signals() -> io::Result<SignalFd> {
    let mut set = SigSet::empty();
    set.add(Signal::SIGTERM);
    set.add(Signal::SIGINT);
    set.thread_block()?;
    Ok(SignalFd::with_flags(&set, SfdFlags::SFD_CLOEXEC)?)
}

/// Becomes readable when a file in `directory` changes. Watching the
/// directory rather than the file sees the atomic renames that replace it.
fn watch_directory(directory: &Path) -> io::Result<Inotify> {
    let watcher = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC)?;
    let events = AddWatchFlags::IN_CLOSE_WRITE
        | AddWatchFlags::IN_MOVED_TO
        | AddWatchFlags::IN_MOVED_FROM
        | AddWatchFlags::IN_DELETE
        | AddWatchFlags::IN_CREATE;
    watcher.add_watch(directory, events)?;
    Ok(watcher)
}

struct Engine {
    epoll: Epoll,
    monitor: Monitor,
    watcher: Inotify,
    /// None while a newer engine has the mice.
    server: Option<Server>,
    socket: PathBuf,
    /// The engine this one took over from. It takes the mice back once this
    /// connection closes, which happens however this process ends.
    _predecessor: Option<UnixStream>,
    /// The newer engine this one stepped aside for, while it runs.
    successor: Option<UnixStream>,
    signals: SignalFd,
    path: PathBuf,
    config: Config,
    problem: String,
    status: Status,
    mice: HashMap<u64, Box<Mouse>>,
    next_token: u64,
    last_speed: Instant,
}

impl Engine {
    /// Wakes the loop with `token` when `fd` has something to read.
    fn watch(&self, fd: impl AsFd, token: u64) -> io::Result<()> {
        Ok(self.epoll.add(fd, EpollEvent::new(EpollFlags::EPOLLIN, token))?)
    }

    fn run(&mut self) -> io::Result<()> {
        self.watch(&self.monitor, MONITOR_TOKEN)?;
        self.watch(&self.watcher, WATCHER_TOKEN)?;
        if let Some(server) = &self.server {
            self.watch(server, SERVER_TOKEN)?;
        }
        self.watch(&self.signals, SIGNAL_TOKEN)?;
        self.reload();
        self.add_present_mice()?;
        let mut events = [EpollEvent::empty(); 32];
        loop {
            let count = match self.epoll.wait(&mut events, EpollTimeout::NONE) {
                Err(Errno::EINTR) => continue,
                result => result?,
            };
            for event in &events[..count] {
                match event.data() {
                    MONITOR_TOKEN => self.handle_changes(),
                    WATCHER_TOKEN => {
                        while self.watcher.read_events().is_ok_and(|events| !events.is_empty()) {}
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
        for token in server.accept(&Message::Status(self.status.clone()), &mut self.next_token) {
            if let Some(client) = server.client(token)
                && let Err(error) = self.epoll.add(client, EpollEvent::new(EpollFlags::EPOLLIN, token))
            {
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
        successor.write_all(Message::SteppedAside.to_line().as_bytes())?;
        // It was watched as a window until now.
        self.epoll.delete(&successor)?;
        self.watch(&successor, SUCCESSOR_TOKEN)?;
        self.successor = Some(successor);
        Ok(())
    }

    /// Takes the mice back once the newer engine stopped.
    fn resume(&mut self) -> io::Result<()> {
        if let Some(successor) = self.successor.take() {
            self.epoll.delete(&successor)?;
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
        self.watch(&server, SERVER_TOKEN)?;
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
        if let Err(error) = self.watch(&*mouse, token) {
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
        self.problem = match Config::load(&self.path) {
            Ok(config) => {
                if config != self.config {
                    info!("applying the changed settings");
                    self.config = config;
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
        if let Err(error) = mouse.configure(&self.config) {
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
            && let Err(error) = self.epoll.delete(&*mouse)
        {
            error!("could not stop watching {}: {error}", mouse.node().display());
        }
    }

    /// Tells open windows what changed, if anything did.
    fn publish(&mut self) {
        let mut mice: Vec<ipc::Mouse> = self.mice.values().map(|mouse| mouse.info()).collect();
        mice.sort_by(|a, b| a.name.cmp(&b.name));
        let status = Status { problem: self.problem.clone(), mice };
        if status != self.status {
            self.status = status;
            if let Some(server) = &mut self.server {
                server.broadcast(&Message::Status(self.status.clone()));
            }
        }
    }
}
