use log::warn;
use mousecurve::ipc::Message;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

/// The socket open windows connect to.
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    clients: Vec<UnixStream>,
}

impl Server {
    pub fn bind(path: PathBuf) -> io::Result<Self> {
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                if UnixStream::connect(&path).is_ok() {
                    return Err(io::Error::other("another mousecurve engine is already running"));
                }
                std::fs::remove_file(&path)?;
                UnixListener::bind(&path)?
            }
            Err(error) => return Err(error),
        };
        listener.set_nonblocking(true)?;
        Ok(Self { listener, path, clients: Vec::new() })
    }

    pub fn has_clients(&self) -> bool {
        !self.clients.is_empty()
    }

    /// Takes in waiting windows and greets each with `greeting`.
    pub fn accept(&mut self, greeting: &Message) {
        let line = greeting.to_line();
        while let Ok((stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            let mut stream = stream;
            if send(&mut stream, &line) {
                log::debug!("a client connected");
                self.clients.push(stream);
            }
        }
    }

    pub fn broadcast(&mut self, message: &Message) {
        if self.clients.is_empty() {
            return;
        }
        let line = message.to_line();
        self.clients.retain_mut(|stream| send(stream, &line));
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

impl AsRawFd for Server {
    fn as_raw_fd(&self) -> RawFd {
        self.listener.as_raw_fd()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
