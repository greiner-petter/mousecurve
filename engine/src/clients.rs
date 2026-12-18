use crate::engine::Engine;
use log::warn;
use mousecurve_core::ipc::{self, Message, Status};
use nix::sys::epoll::{EpollEvent, EpollFlags};
use nix::unistd::{AccessFlags, access};
use std::io;

const UINPUT: &str = "/dev/uinput";

impl Engine {
    pub fn accept(&mut self) {
        let Some(server) = &mut self.server else { return };
        for token in server.accept(&Message::Status(self.status.clone())) {
            if let Some(client) = server.client(token)
                && let Err(error) = self.epoll.add(client, EpollEvent::new(EpollFlags::EPOLLIN, token))
            {
                warn!("could not watch a window: {error}");
            }
        }
    }

    pub fn read(&mut self, token: u64) -> io::Result<()> {
        match self.server.as_mut().and_then(|server| server.read(token)) {
            Some(successor) => self.step_aside(successor),
            None => Ok(()),
        }
    }

    pub fn publish(&mut self) {
        let mut mice: Vec<ipc::Mouse> = self.mice.iter().map(|(_, mouse)| mouse.info()).collect();
        mice.sort_by(|a, b| a.name.cmp(&b.name));
        let missing_access = !self.denied.is_empty() || access(UINPUT, AccessFlags::R_OK | AccessFlags::W_OK).is_err();
        let status = Status { active: self.config.active, problem: self.problem.clone(), missing_access, mice };
        if status != self.status {
            self.status = status;
            if let Some(server) = &mut self.server {
                server.broadcast(&Message::Status(self.status.clone()));
            }
        }
    }
}
