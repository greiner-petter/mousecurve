use anyhow::{Context, bail};
use mousecurve_core::ipc::{self, Message, Request, Status};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

pub struct Connection {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl Connection {
    pub fn open() -> anyhow::Result<Self> {
        let stream = UnixStream::connect(ipc::socket_path()?).context("the engine is not running")?;
        Ok(Self { writer: stream.try_clone()?, reader: BufReader::new(stream) })
    }

    pub fn next(&mut self) -> anyhow::Result<Option<Message>> {
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        Ok(Some(Message::from_line(&line).context("the engine sent something unexpected")?))
    }

    pub fn status(&mut self) -> anyhow::Result<Status> {
        match self.next()? {
            Some(Message::Status(status)) => Ok(status),
            _ => bail!("the engine sent something unexpected"),
        }
    }

    pub fn send(&mut self, request: Request) -> anyhow::Result<()> {
        Ok(self.writer.write_all(request.to_line().as_bytes())?)
    }
}
