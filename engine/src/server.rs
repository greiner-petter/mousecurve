use log::warn;
use mousecurve_core::ipc::{self, Message};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const HANDOVER_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    clients: HashMap<u64, UnixStream>,
}

pub enum Request {
    None,
    StepAside(UnixStream),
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
        Ok(Some(Self { listener, path: path.to_owned(), clients: HashMap::new() }))
    }

    pub fn has_clients(&self) -> bool {
        !self.clients.is_empty()
    }

    pub fn accept(&mut self, greeting: &Message, next_token: &mut u64) -> Vec<u64> {
        let line = greeting.to_line();
        let mut accepted = Vec::new();
        while let Ok((mut stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() || !send(&mut stream, &line) {
                continue;
            }
            let token = *next_token;
            *next_token += 1;
            accepted.push(token);
            self.clients.insert(token, stream);
        }
        accepted
    }

    pub fn client(&self, token: u64) -> Option<&UnixStream> {
        self.clients.get(&token)
    }

    pub fn owns(&self, token: u64) -> bool {
        self.clients.contains_key(&token)
    }

    pub fn read(&mut self, token: u64) -> Request {
        let Some(stream) = self.clients.get_mut(&token) else { return Request::None };
        let mut buffer = [0; 64];
        match stream.read(&mut buffer) {
            Ok(count) if count > 0 && buffer[..count] == *ipc::STEP_ASIDE.as_bytes() => {
                let stream = self.clients.remove(&token).expect("present");
                let _ = stream.set_nonblocking(false);
                Request::StepAside(stream)
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Request::None,
            _ => {
                self.clients.remove(&token);
                Request::None
            }
        }
    }

    pub fn broadcast(&mut self, message: &Message) {
        if self.clients.is_empty() {
            return;
        }
        let line = message.to_line();
        self.clients.retain(|_, stream| send(stream, &line));
    }
}

pub fn ask_to_step_aside(path: &Path) -> anyhow::Result<UnixStream> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(HANDOVER_TIMEOUT))?;
    stream.write_all(ipc::STEP_ASIDE.as_bytes())?;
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
