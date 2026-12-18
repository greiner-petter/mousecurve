mod discovery;
mod mouse;
mod server;
mod twin;

use anyhow::Context;
use discovery::{Change, Monitor};
use log::{error, info, warn};
use mouse::Mouse;
use mousecurve_core::config::{self, Config};
use mousecurve_core::ipc::{self, Message, Status};
use nix::errno::Errno;
use nix::sys::epoll::{Epoll, EpollCreateFlags, EpollEvent, EpollFlags, EpollTimeout};
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};
use nix::sys::signal::{SigSet, Signal};
use nix::sys::signalfd::{SfdFlags, SignalFd};
use nix::unistd::{AccessFlags, access};
use server::{Request, Server};
use std::collections::{HashMap, HashSet};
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
const FIRST_TOKEN: u64 = 16;

const REBIND_ATTEMPTS: u32 = 40;
const REBIND_INTERVAL: Duration = Duration::from_millis(50);
const UINPUT: &str = "/dev/uinput";

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let path = config::path()?;
    let directory = path.parent().context("the config file has no folder")?;
    std::fs::create_dir_all(directory).with_context(|| format!("creating {}", directory.display()))?;
    info!("following {}", path.display());
    let socket = ipc::socket_path()?;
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
        denied: HashSet::new(),
        next_token: FIRST_TOKEN,
        last_speed: Instant::now(),
    };
    engine.run().context("the input loop stopped")
}

fn termination_signals() -> io::Result<SignalFd> {
    let mut set = SigSet::empty();
    set.add(Signal::SIGTERM);
    set.add(Signal::SIGINT);
    set.thread_block()?;
    Ok(SignalFd::with_flags(&set, SfdFlags::SFD_CLOEXEC)?)
}

/// The directory rather than the file, to see the atomic renames that replace it.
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
    server: Option<Server>,
    socket: PathBuf,
    _predecessor: Option<UnixStream>,
    successor: Option<UnixStream>,
    signals: SignalFd,
    path: PathBuf,
    config: Config,
    problem: String,
    status: Status,
    mice: HashMap<u64, Mouse>,
    denied: HashSet<PathBuf>,
    next_token: u64,
    last_speed: Instant,
}

impl Engine {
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
                    token if token >= server::FIRST_TOKEN => self.read(token)?,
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
        for token in server.accept(&Message::Status(self.status.clone())) {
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

    fn step_aside(&mut self, mut successor: UnixStream) -> io::Result<()> {
        info!("stepping aside for a newer engine");
        for token in self.mice.keys().copied().collect::<Vec<_>>() {
            self.remove(token);
        }
        self.server = None;
        self.status = Status::default();
        successor.write_all(Message::SteppedAside.to_line().as_bytes())?;
        // It was watched as a window until now.
        self.epoll.delete(&successor)?;
        self.watch(&successor, SUCCESSOR_TOKEN)?;
        self.successor = Some(successor);
        Ok(())
    }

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
                Change::Changed(node) => self.retry(&node),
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
        let opened = Mouse::open(node);
        if opened.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied) {
            self.denied.insert(node.to_path_buf());
        } else {
            self.denied.remove(node);
        }
        let mut mouse = match opened {
            Ok(Some(mouse)) => mouse,
            Ok(None) => return,
            Err(error) => {
                warn!("could not open {}: {error}", node.display());
                return;
            }
        };
        let token = self.next_token;
        self.next_token += 1;
        if let Err(error) = self.watch(&mouse, token) {
            warn!("could not watch {}: {error}", node.display());
            return;
        }
        self.configure(&mut mouse);
        info!("added {} ({})", node.display(), mouse.info().name);
        self.mice.insert(token, mouse);
    }

    fn retry(&mut self, node: &Path) {
        let Some(mouse) = self.mice.values_mut().find(|mouse| mouse.node() == node) else {
            return self.add(node);
        };
        if !mouse.engaged()
            && let Err(error) = mouse.configure(&self.config)
        {
            warn!("could not take over {}: {error}", node.display());
        }
    }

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
        self.denied.remove(node);
        let tokens: Vec<u64> =
            self.mice.iter().filter(|(_, mouse)| mouse.node() == node).map(|(token, _)| *token).collect();
        for token in tokens {
            info!("removed {}", node.display());
            self.remove(token);
        }
    }

    fn remove(&mut self, token: u64) {
        if let Some(mouse) = self.mice.remove(&token)
            && let Err(error) = self.epoll.delete(&mouse)
        {
            error!("could not stop watching {}: {error}", mouse.node().display());
        }
    }

    fn publish(&mut self) {
        let mut mice: Vec<ipc::Mouse> = self.mice.values().map(|mouse| mouse.info()).collect();
        mice.sort_by(|a, b| a.name.cmp(&b.name));
        let missing_access = !self.denied.is_empty() || access(UINPUT, AccessFlags::R_OK | AccessFlags::W_OK).is_err();
        let status = Status { problem: self.problem.clone(), missing_access, mice };
        if status != self.status {
            self.status = status;
            if let Some(server) = &mut self.server {
                server.broadcast(&Message::Status(self.status.clone()));
            }
        }
    }
}
