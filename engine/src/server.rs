use log::warn;
use mousecurve_core::ipc::{Message, Request};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const HANDOVER_TIMEOUT: Duration = Duration::from_secs(5);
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
    clients: HashMap<u64, Client>,
    next_token: u64,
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
        Ok(Some(Self { listener, path: path.to_owned(), clients: HashMap::new(), next_token: FIRST_TOKEN }))
    }

    pub fn wants_speed(&self) -> bool {
        self.clients.values().any(|client| client.wants_speed)
    }

    pub fn accept(&mut self, greeting: &Message) -> Vec<u64> {
        let line = greeting.to_line();
        let mut accepted = Vec::new();
        while let Ok((mut stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() || !send(&mut stream, &line) {
                continue;
            }
            let token = self.next_token;
            self.next_token += 1;
            accepted.push(token);
            self.clients.insert(token, Client { stream, pending: Vec::new(), wants_speed: false });
        }
        accepted
    }

    pub fn client(&self, token: u64) -> Option<&UnixStream> {
        self.clients.get(&token).map(|client| &client.stream)
    }

    pub fn read(&mut self, token: u64) -> Option<UnixStream> {
        let client = self.clients.get_mut(&token)?;
        let mut buffer = [0; 256];
        match client.stream.read(&mut buffer) {
            Ok(count) if count > 0 => client.pending.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return None,
            _ => {
                self.clients.remove(&token);
                return None;
            }
        }
        while let Some(end) = client.pending.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = client.pending.drain(..=end).collect();
            match std::str::from_utf8(&line).ok().and_then(Request::from_line) {
                Some(Request::Speed) => client.wants_speed = true,
                Some(Request::StepAside) => {
                    let stream = self.clients.remove(&token)?.stream;
                    let _ = stream.set_nonblocking(false);
                    return Some(stream);
                }
                None => {
                    warn!("dropping a client that sent something unexpected");
                    self.clients.remove(&token);
                    return None;
                }
            }
        }
        if client.pending.len() > MAX_PENDING_BYTES {
            self.clients.remove(&token);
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

pub fn ask_to_step_aside(path: &Path) -> anyhow::Result<UnixStream> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(HANDOVER_TIMEOUT))?;
    stream.write_all(Request::StepAside.to_line().as_bytes())?;
    let expected = Message::SteppedAside.to_line();
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => anyhow::bail!("the running engine closed the connection"),
            Ok(_) if line == expected => return Ok(stream),
            Ok(_) => {}
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                anyhow::bail!("the running engine did not let go; it may be an older version")
            }
            Err(error) => return Err(error.into()),
        }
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
