use crate::ipc::{self, Message};
use log::warn;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a newly started engine waits for the running one to let go.
const HANDOVER_TIMEOUT: Duration = Duration::from_secs(5);

/// The socket open windows connect to.
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    clients: HashMap<u64, UnixStream>,
}

/// What a client said.
pub enum Request {
    /// Nothing that needs an answer; the client may have gone.
    None,
    /// A newer engine wants the mice. Hand it the connection to hold.
    StepAside(UnixStream),
}

impl Server {
    /// Binds the socket. `Ok(None)` means another engine is running there.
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

    /// Takes in waiting clients and greets each with `greeting`. Returns the
    /// token of each new client, counted on from `next_token`.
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

    /// Reads what the client behind `token` sent. Windows send nothing, so
    /// this mostly notices them closing.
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

/// Asks the engine running at `path` to let go of the mice, and waits until
/// it has. Returns the connection, which must stay open: the other engine
/// takes over again once it closes.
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

/// Sends a whole line or gives up on the window. A window too slow to take
/// a line is dropped rather than allowed to stall the mice; it reconnects.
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
