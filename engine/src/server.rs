use log::warn;
use mousecurve_core::ipc::{Message, Request};
use slab::Slab;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
pub const FIRST_TOKEN: u64 = 1 << 32;

const MAX_PENDING_BYTES: usize = 1024;

struct Client {
    stream: UnixStream,
    pending: Vec<u8>,
    wants_speed: bool,
}

pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    clients: Slab<Client>,
}

fn key(token: u64) -> usize {
    (token - FIRST_TOKEN) as usize
}

impl Server {
    pub fn bind(path: &Path) -> io::Result<Option<Self>> {
        let listener = match UnixListener::bind(path) {
            Ok(listener) => listener,
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                if UnixStream::connect(path).is_ok() {
                    return Ok(None);
                }
                std::fs::remove_file(path)?;
                UnixListener::bind(path)?
            }
            Err(error) => return Err(error),
        };
        listener.set_nonblocking(true)?;
        Ok(Some(Self { listener, path: path.to_owned(), clients: Slab::new() }))
    }

    pub fn wants_speed(&self) -> bool {
        self.clients.iter().any(|(_, client)| client.wants_speed)
    }

    pub fn accept(&mut self, greeting: &Message) -> Vec<u64> {
        let line = greeting.to_line();
        let mut accepted = Vec::new();
        while let Ok((mut stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() || !send(&mut stream, &line) {
                continue;
            }
            let key = self.clients.insert(Client { stream, pending: Vec::new(), wants_speed: false });
            accepted.push(FIRST_TOKEN + key as u64);
        }
        accepted
    }

    pub fn client(&self, token: u64) -> Option<&UnixStream> {
        self.clients.get(key(token)).map(|client| &client.stream)
    }

    pub fn read(&mut self, token: u64) -> Option<UnixStream> {
        let key = key(token);
        let client = self.clients.get_mut(key)?;
        let mut buffer = [0; 256];
        match client.stream.read(&mut buffer) {
            Ok(count) if count > 0 => client.pending.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return None,
            _ => {
                self.clients.remove(key);
                return None;
            }
        }
        while let Some(end) = client.pending.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = client.pending.drain(..=end).collect();
            match std::str::from_utf8(&line).ok().and_then(Request::from_line) {
                Some(Request::Speed) => client.wants_speed = true,
                Some(Request::StepAside) => {
                    let stream = self.clients.try_remove(key)?.stream;
                    let _ = stream.set_nonblocking(false);
                    return Some(stream);
                }
                None => {
                    warn!("dropping a client that sent something unexpected");
                    self.clients.remove(key);
                    return None;
                }
            }
        }
        if client.pending.len() > MAX_PENDING_BYTES {
            self.clients.remove(key);
        }
        None
    }

    pub fn broadcast(&mut self, message: &Message) {
        if self.clients.is_empty() {
            return;
        }
        let line = message.to_line();
        self.clients.retain(|_, client| send(&mut client.stream, &line));
    }

    pub fn broadcast_speed(&mut self, speed: f64) {
        let line = Message::Speed(speed).to_line();
        self.clients.retain(|_, client| !client.wants_speed || send(&mut client.stream, &line));
    }
}

fn send(stream: &mut UnixStream, line: &str) -> bool {
    match stream.write(line.as_bytes()) {
        Ok(written) if written == line.len() => true,
        Ok(_) => {
            warn!("dropping a window that is not keeping up");
            false
        }
        Err(_) => false,
    }
}

impl AsFd for Server {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
