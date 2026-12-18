use crate::engine::{Engine, SERVER_TOKEN, SUCCESSOR_TOKEN};
use crate::server::Server;
use log::info;
use mousecurve_core::ipc::{Message, Request, Status};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

const HANDOVER_TIMEOUT: Duration = Duration::from_secs(5);
const REBIND_ATTEMPTS: u32 = 40;
const REBIND_INTERVAL: Duration = Duration::from_millis(50);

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

impl Engine {
    pub fn step_aside(&mut self, mut successor: UnixStream) -> io::Result<()> {
        info!("stepping aside for a newer engine");
        self.remove_all();
        self.server = None;
        self.status = Status::default();
        successor.write_all(Message::SteppedAside.to_line().as_bytes())?;
        // It was watched as a window until now.
        self.epoll.delete(&successor)?;
        self.watch(&successor, SUCCESSOR_TOKEN)?;
        self.successor = Some(successor);
        Ok(())
    }

    pub fn resume(&mut self) -> io::Result<()> {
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
}
