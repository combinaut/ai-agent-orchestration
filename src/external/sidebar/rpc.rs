use super::{Duration, Instant, Session, Value, io, json};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net,
};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
};
const LIMIT: usize = 1 << 20;
fn wait(stream: &UnixStream, flag: PollFlags, end: Instant) -> io::Result<()> {
    let time = end.saturating_duration_since(Instant::now());
    let timeout = Timespec::try_from(time).map_err(io::Error::other)?;
    let mut fds = [PollFd::new(stream, flag)];
    if time.is_zero() || poll(&mut fds, Some(&timeout))? == 0 {
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(())
}
fn frame(mut stream: &UnixStream, mut input: &[u8], end: Instant) -> io::Result<Value> {
    while !input.is_empty() {
        wait(stream, PollFlags::OUT, end)?;
        let n = stream.write(input)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        input = &input[n..];
    }
    let mut reply = Vec::new();
    let mut buf = [0; 8192];
    while reply.len() < LIMIT {
        wait(stream, PollFlags::IN, end)?;
        let n = stream.read(&mut buf)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let line = buf[..n].split(|b| *b == b'\n').next().unwrap_or_default();
        reply.extend_from_slice(line);
        if line.len() < n && reply.len() < LIMIT {
            return Ok(serde_json::from_slice(&reply)?);
        }
    }
    Err(io::Error::other("Herdr reply exceeds 1 MiB"))
}
impl Session {
    fn connect(&self, end: Instant) -> io::Result<UnixStream> {
        let fd = net::socket(net::AddressFamily::UNIX, net::SocketType::STREAM, None)?;
        let stream = UnixStream::from(fd);
        stream.set_nonblocking(true)?;
        let address = net::SocketAddrUnix::new(&self.socket)?;
        match net::connect(&stream, &address) {
            Ok(()) => (),
            Err(rustix::io::Errno::INPROGRESS) => {
                wait(&stream, PollFlags::OUT, end)?;
                net::sockopt::socket_error(&stream)??;
            }
            Err(e) => return Err(e.into()),
        }
        Ok(stream)
    }
    pub(super) fn call(&self, method: &str, params: &Value) -> io::Result<Value> {
        self.call_until(method, params, Instant::now() + Duration::from_secs(1))
    }

    pub(super) fn call_until(
        &self,
        method: &str,
        params: &Value,
        end: Instant,
    ) -> io::Result<Value> {
        if Instant::now() >= end {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let request = json!({"id":"sidebar","method":method,"params":params});
        let mut bytes = serde_json::to_vec(&request)?;
        bytes.push(b'\n');
        if bytes.len() > LIMIT {
            return Err(io::Error::other("Herdr request exceeds 1 MiB"));
        }
        let mut reply = frame(&self.connect(end)?, &bytes, end)?;
        if let Some(error) = reply.get("error") {
            return Err(io::Error::other(format!("{method}: {error}")));
        }
        reply
            .get_mut("result")
            .map(Value::take)
            .ok_or_else(|| io::Error::other("missing Herdr result"))
    }
}
