mod discovery;
mod mouse;
mod poller;
mod twin;

use discovery::{Change, Monitor};
use log::{info, warn};
use mouse::{Mouse, Opened};
use mousecurve_core::Motion;
use mousecurve_dbus::DeviceInfo;
use mousecurve_profile::Settings;
use poller::{Poller, Waker};
use std::collections::HashMap;
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use tokio::sync::watch;

#[derive(Clone, Debug, PartialEq)]
pub struct SpeedSample {
    pub device: String,
    pub input_speed: f64,
    pub output_speed: f64,
}

enum Command {
    Apply(Arc<Settings>),
    Stop,
}

pub struct InputHandle {
    commands: Sender<Command>,
    waker: Arc<Waker>,
    thread: Option<JoinHandle<()>>,
    pub devices: watch::Receiver<Vec<DeviceInfo>>,
    pub speed: watch::Receiver<Option<SpeedSample>>,
    pub speed_wanted: Arc<AtomicBool>,
}

impl InputHandle {
    pub fn spawn(settings: Settings) -> io::Result<Self> {
        let (commands, receiver) = channel();
        let waker = Arc::new(Waker::new()?);
        let (devices_sender, devices) = watch::channel(Vec::new());
        let (speed_sender, speed) = watch::channel(None);
        let speed_wanted = Arc::new(AtomicBool::new(false));
        let (started_sender, started) = channel();
        let thread_waker = Arc::clone(&waker);
        let thread_speed_wanted = Arc::clone(&speed_wanted);
        let thread = std::thread::Builder::new().name("input".into()).spawn(move || {
            let setup = Poller::new().and_then(|poller| Ok((poller, Monitor::new()?)));
            let (poller, monitor) = match setup {
                Ok(parts) => {
                    let _ = started_sender.send(Ok(()));
                    parts
                }
                Err(error) => {
                    let _ = started_sender.send(Err(error));
                    return;
                }
            };
            let mut input = Input {
                poller,
                monitor,
                waker: thread_waker,
                commands: receiver,
                settings: Arc::new(settings),
                mice: HashMap::new(),
                next_token: FIRST_MOUSE_TOKEN,
                devices: devices_sender,
                speed: speed_sender,
                speed_wanted: thread_speed_wanted,
            };
            if let Err(error) = input.run() {
                log::error!("input loop stopped: {error}");
            }
        })?;
        started.recv().map_err(io::Error::other)??;
        Ok(Self { commands, waker, thread: Some(thread), devices, speed, speed_wanted })
    }

    pub fn apply(&self, settings: Settings) {
        self.send(Command::Apply(Arc::new(settings)));
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_ok()
            && let Err(error) = self.waker.wake()
        {
            warn!("could not wake the input loop: {error}");
        }
    }
}

impl Drop for InputHandle {
    fn drop(&mut self) {
        self.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

const MONITOR_TOKEN: u64 = 0;
const WAKER_TOKEN: u64 = 1;
const FIRST_MOUSE_TOKEN: u64 = 2;

struct Input {
    poller: Poller,
    monitor: Monitor,
    waker: Arc<Waker>,
    commands: Receiver<Command>,
    settings: Arc<Settings>,
    mice: HashMap<u64, Box<Mouse>>,
    next_token: u64,
    devices: watch::Sender<Vec<DeviceInfo>>,
    speed: watch::Sender<Option<SpeedSample>>,
    speed_wanted: Arc<AtomicBool>,
}

impl Input {
    fn run(&mut self) -> io::Result<()> {
        self.poller.add(self.monitor.as_raw_fd(), MONITOR_TOKEN)?;
        self.poller.add(self.waker.as_raw_fd(), WAKER_TOKEN)?;
        for node in discovery::present_mice()? {
            self.add(&node);
        }
        self.publish_devices();
        let mut ready = Vec::new();
        loop {
            self.poller.wait(&mut ready)?;
            for &token in &ready {
                match token {
                    MONITOR_TOKEN => self.handle_changes(),
                    WAKER_TOKEN => {
                        if !self.handle_commands() {
                            return Ok(());
                        }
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
        self.publish_devices();
    }

    fn handle_commands(&mut self) -> bool {
        self.waker.reset();
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Apply(settings) => {
                    self.settings = settings;
                    for mouse in self.mice.values_mut() {
                        if let Err(error) = mouse.configure(&self.settings) {
                            warn!("could not configure {}: {error}", mouse.node().display());
                        }
                    }
                    self.publish_devices();
                }
                Command::Stop => return false,
            }
        }
        true
    }

    fn pump(&mut self, token: u64) {
        let wanted = self.speed_wanted.load(Ordering::Relaxed);
        let speed = &self.speed;
        let Some(mouse) = self.mice.get_mut(&token) else { return };
        let result = mouse.pump(|device, motion: Motion| {
            if wanted {
                speed.send_replace(Some(SpeedSample {
                    device: device.to_owned(),
                    input_speed: motion.input_speed,
                    output_speed: motion.output_speed,
                }));
            }
        });
        if let Err(error) = result {
            info!("lost {}: {error}", mouse.node().display());
            self.remove(token);
            self.publish_devices();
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
        if let Err(error) = mouse.configure(&self.settings) {
            warn!("could not configure {}: {error}", node.display());
        }
        info!("added {} ({})", node.display(), mouse.info().name);
        self.mice.insert(token, mouse);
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
        if let Some(mouse) = self.mice.remove(&token) {
            let _ = self.poller.remove(mouse.as_raw_fd());
        }
    }

    fn publish_devices(&self) {
        let mut devices: Vec<DeviceInfo> = self.mice.values().map(|mouse| mouse.info()).collect();
        devices.sort_by(|a, b| a.id.cmp(&b.id));
        self.devices.send_if_modified(|current| {
            let changed = *current != devices;
            *current = devices;
            changed
        });
    }
}
