use rustix::{
    fs::{OFlags, fcntl_setfl},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    cell::{Cell, RefCell},
    io::{self, Read},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

thread_local! {
    static CLEANUP: Cell<Option<Instant>> = const { Cell::new(None) };
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

pub(in crate::external::remote) fn cancel_on(stop: Option<Arc<AtomicBool>>) {
    STOP.replace(stop);
}

pub(in crate::external::remote) fn cleanup(f: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    CLEANUP.set(Some(Instant::now() + Duration::from_secs(4)));
    let result = f();
    CLEANUP.set(None);
    result
}

fn deadline(limit: Duration) -> Instant {
    let now = Instant::now();
    let command = now + limit.min(Duration::from_secs(2));
    match CLEANUP.get() {
        Some(end) => end.min(command),
        None if STOP.with_borrow(Option::is_some) => command,
        None => now + limit,
    }
}

fn check_stop() -> io::Result<()> {
    if STOP.with_borrow(|flag| flag.as_ref().is_some_and(|f| f.load(Ordering::Relaxed))) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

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

pub(in crate::external::remote) fn capture(
    mut command: Command,
    limit: Duration,
) -> io::Result<Vec<u8>> {
    check_stop()?;
    let deadline = deadline(limit);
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
        Err(io::Error::other(
            "Tailscale command failed. Check Tailscale and try again.",
        ))
    }
}
fn drain(pipe: &mut impl Read, child: &mut Child, deadline: Instant) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut block = [0; 16384];
    while Instant::now() < deadline {
        check_stop()?;
        let n = match pipe.read(&mut block) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(e) => return Err(e),
        };
        if bytes.len() + n > 1024 * 1024 {
            return Err(io::Error::other(
                "Too much Tailscale output. Check Tailscale and try again.",
            ));
        }
        if n > 0 {
            bytes.extend_from_slice(&block[..n]);
            continue;
        }
        if let Some(status) = child.try_wait()? {
            return success(status, bytes);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "Command timed out. Check Tailscale and try again.",
    ))
}
