use crate::discovery::Monitor;
use crate::mouse::Mouse;
use crate::server::Server;
use crate::{devices, handover, server, settings};
use anyhow::Context;
use log::info;
use mousecurve_core::config::{self, Config};
use mousecurve_core::ipc::{self, Status};
use nix::errno::Errno;
use nix::sys::epoll::{Epoll, EpollCreateFlags, EpollEvent, EpollFlags, EpollTimeout};
use nix::sys::inotify::Inotify;
use nix::sys::signal::{SigSet, Signal};
use nix::sys::signalfd::{SfdFlags, SignalFd};
use slab::Slab;
use std::collections::HashSet;
use std::io;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Instant;

pub const MONITOR_TOKEN: u64 = 0;
pub const WATCHER_TOKEN: u64 = 1;
pub const SERVER_TOKEN: u64 = 2;
pub const SIGNAL_TOKEN: u64 = 3;
pub const SUCCESSOR_TOKEN: u64 = 4;

fn termination_signals() -> io::Result<SignalFd> {
    let mut set = SigSet::empty();
    set.add(Signal::SIGTERM);
    set.add(Signal::SIGINT);
    set.thread_block()?;
    Ok(SignalFd::with_flags(&set, SfdFlags::SFD_CLOEXEC)?)
}

pub struct Engine {
    pub epoll: Epoll,
    pub monitor: Monitor,
    pub watcher: Inotify,
    pub server: Option<Server>,
    pub socket: PathBuf,
    pub _predecessor: Option<UnixStream>,
    pub successor: Option<UnixStream>,
    pub signals: SignalFd,
    pub path: PathBuf,
    pub config: Config,
    pub problem: String,
    pub status: Status,
    pub mice: Slab<Mouse>,
    pub denied: HashSet<PathBuf>,
    pub last_speed: Instant,
}

impl Engine {
    pub fn start() -> anyhow::Result<Self> {
        let path = config::path()?;
        let directory = path.parent().context("the config file has no folder")?;
        std::fs::create_dir_all(directory).with_context(|| format!("creating {}", directory.display()))?;
        info!("following {}", path.display());
        let socket = ipc::socket_path()?;
        let (server, predecessor) = match Server::bind(&socket).context("opening the socket for windows")? {
            Some(server) => (server, None),
            None => {
                info!("asking the running engine to step aside");
                let predecessor =
                    handover::ask_to_step_aside(&socket).context("taking over from the running engine")?;
                let server = Server::bind(&socket)?.context("the running engine kept its socket")?;
                (server, Some(predecessor))
            }
        };
        Ok(Engine {
            epoll: Epoll::new(EpollCreateFlags::EPOLL_CLOEXEC)?,
            monitor: Monitor::new().context("watching for mice")?,
            watcher: settings::watch_directory(directory).context("watching the settings")?,
            server: Some(server),
            socket,
            _predecessor: predecessor,
            successor: None,
            signals: termination_signals()?,
            path,
            config: Config::default(),
            problem: String::new(),
            status: Status::default(),
            mice: Slab::new(),
            denied: HashSet::new(),
            last_speed: Instant::now(),
        })
    }

    pub fn watch(&self, fd: impl AsFd, token: u64) -> io::Result<()> {
        Ok(self.epoll.add(fd, EpollEvent::new(EpollFlags::EPOLLIN, token))?)
    }

    pub fn run(&mut self) -> io::Result<()> {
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
                    WATCHER_TOKEN if self.settings_changed() => self.reload(),
                    WATCHER_TOKEN => {}
                    SERVER_TOKEN => self.accept(),
                    SIGNAL_TOKEN => {
                        info!("stopping");
                        return Ok(());
                    }
                    SUCCESSOR_TOKEN => self.resume()?,
                    token if token >= server::FIRST_TOKEN => self.read(token)?,
                    token => self.pump(devices::key(token)),
                }
            }
        }
    }
}
