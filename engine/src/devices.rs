use crate::discovery;
use crate::discovery::Change;
use crate::engine::Engine;
use crate::mouse::Mouse;
use log::{error, info, warn};
use nix::errno::Errno;
use nix::sys::epoll::{EpollEvent, EpollFlags};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

const FIRST_TOKEN: u64 = 16;
const SPEED_INTERVAL: Duration = Duration::from_micros(16_667);

pub fn token(key: usize) -> u64 {
    FIRST_TOKEN + key as u64
}

pub fn key(token: u64) -> usize {
    (token - FIRST_TOKEN) as usize
}

impl Engine {
    pub fn add_present_mice(&mut self) -> io::Result<()> {
        for node in discovery::present_mice()? {
            self.add(&node);
        }
        self.publish();
        Ok(())
    }

    pub fn handle_changes(&mut self) {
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

    pub fn pump(&mut self, key: usize) {
        let Some(mouse) = self.mice.get_mut(key) else { return };
        let mut latest = None;
        let result = mouse.pump(|motion| latest = Some(motion.input_speed));
        if let Err(error) = result {
            info!("lost {}: {error}", mouse.node().display());
            self.remove(key);
            self.publish();
            return;
        }
        if let Some(speed) = latest
            && let Some(server) = &mut self.server
            && server.wants_speed()
            && self.last_speed.elapsed() >= SPEED_INTERVAL
        {
            self.last_speed = Instant::now();
            server.broadcast_speed(speed);
        }
    }

    fn key_of(&self, node: &Path) -> Option<usize> {
        self.mice.iter().find(|(_, mouse)| mouse.node() == node).map(|(key, _)| key)
    }

    fn add(&mut self, node: &Path) {
        if self.key_of(node).is_some() {
            return;
        }
        let opened = Mouse::open(node);
        if opened.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied) {
            self.denied.insert(node.to_path_buf());
        } else {
            self.denied.remove(node);
        }
        let mouse = match opened {
            Ok(Some(mouse)) => mouse,
            Ok(None) => return,
            Err(error) => {
                warn!("could not open {}: {error}", node.display());
                return;
            }
        };
        info!("added {} ({})", node.display(), mouse.info().name);
        let key = self.mice.insert(mouse);
        self.configure(key);
    }

    fn retry(&mut self, node: &Path) {
        match self.key_of(node) {
            Some(key) if !self.mice[key].engaged() => self.configure(key),
            Some(_) => {}
            None => self.add(node),
        }
    }

    pub fn configure(&mut self, key: usize) {
        let mouse = &mut self.mice[key];
        if let Err(error) = mouse.configure(&self.config) {
            warn!("could not take over {}: {error}", mouse.node().display());
        }
        let watched = if mouse.engaged() {
            self.epoll.add(&*mouse, EpollEvent::new(EpollFlags::EPOLLIN, token(key)))
        } else {
            self.epoll.delete(&*mouse)
        };
        if let Err(error) = watched
            && error != Errno::EEXIST
            && error != Errno::ENOENT
        {
            error!("could not change the watch on {}: {error}", mouse.node().display());
        }
    }

    fn remove_node(&mut self, node: &Path) {
        self.denied.remove(node);
        if let Some(key) = self.key_of(node) {
            info!("removed {}", node.display());
            self.remove(key);
        }
    }

    fn remove(&mut self, key: usize) {
        if let Some(mouse) = self.mice.try_remove(key)
            && let Err(error) = self.epoll.delete(&mouse)
            && error != Errno::ENOENT
        {
            error!("could not stop watching {}: {error}", mouse.node().display());
        }
    }

    pub fn remove_all(&mut self) {
        for key in self.mice.iter().map(|(key, _)| key).collect::<Vec<_>>() {
            self.remove(key);
        }
    }
}
