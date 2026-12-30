use rustix::{
    fs::{OFlags, fcntl_setfl},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    io::{self, Read},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub(in crate::external::remote) struct Group(Child);

impl Group {
    pub(in crate::external::remote) fn start(mut command: Command) -> io::Result<Self> {
        command
            .process_group(0)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Self)
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(Some(_))) {
            return;
        }
        let _ = kill_process_group(Pid::from_child(&self.0), Signal::KILL);
        let _ = self.0.wait();
    }
}

pub(super) fn capture(mut command: Command, limit: Duration) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + limit;
    command.stdout(Stdio::piped());
    let mut group = Group::start(command)?;
    let mut pipe = group
        .0
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Missing output"))?;
    fcntl_setfl(&pipe, OFlags::NONBLOCK)?;
    drain(&mut pipe, &mut group.0, deadline)
}
fn success(status: std::process::ExitStatus, bytes: Vec<u8>) -> io::Result<Vec<u8>> {
    if status.success() {
        Ok(bytes)
    } else {
        Err(io::Error::other("Tailscale command failed"))
    }
}
fn drain(pipe: &mut impl Read, child: &mut Child, deadline: Instant) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut block = [0; 16384];
    while Instant::now() < deadline {
        match pipe.read(&mut block) {
            Ok(0) => {
                if let Some(status) = child.try_wait()? {
                    return success(status, bytes);
                }
            }
            Ok(n) => {
                if bytes.len() + n > 1024 * 1024 {
                    return Err(io::Error::other("Too much Tailscale output"));
                }
                bytes.extend_from_slice(&block[..n]);
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(io::ErrorKind::TimedOut.into())
}
