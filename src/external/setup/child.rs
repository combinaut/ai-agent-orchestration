use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    ffi::OsStr,
    io::{self, Write},
    os::unix::process::ExitStatusExt as _,
    process::{ExitStatus, Output},
    time::{Duration, Instant},
};
use subprocess::{Exec, ExecExt, Job, Redirection, unix::ExitStatusExt as _};

mod signals;
pub(crate) use signals::watch_downloads;
pub(crate) const PROBE_LIMIT: usize = 8;
pub(crate) const LIMIT: Duration = Duration::from_secs(10);
pub(crate) const DOWNLOAD: Duration = Duration::from_secs(300);
const MAX_OUTPUT: usize = 16 * 1024 * 1024;

pub(crate) fn run(
    program: impl AsRef<OsStr>,
    configure: impl FnOnce(Exec) -> Exec,
) -> io::Result<Output> {
    timed(program, LIMIT, configure)
}

pub(super) fn timed(
    program: impl AsRef<OsStr>,
    limit: Duration,
    configure: impl FnOnce(Exec) -> Exec,
) -> io::Result<Output> {
    let program = program.as_ref();
    execute(configure(Exec::cmd(program)), limit)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", program.to_string_lossy())))
}

fn execute(command: Exec, limit: Duration) -> io::Result<Output> {
    capture_command(command.stdin(Redirection::Null), limit)
}
pub(crate) fn capture_command(command: Exec, limit: Duration) -> io::Result<Output> {
    if limit == DOWNLOAD
        && let Some(probes) = signals::DOWNLOADS.get()
    {
        return probes.run(command, limit);
    }
    Probes::default().run(command, limit)
}
#[derive(Default, Clone)]
pub(crate) struct Probes(std::sync::Arc<std::sync::Mutex<Active>>);
#[derive(Default)]
struct Active {
    closed: bool,
    groups: Vec<Pid>,
}
impl Probes {
    pub(crate) fn closed(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .closed
    }
    pub(crate) fn close(&self) {
        let mut active = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        active.closed = true;
        for group in active.groups.drain(..) {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
    fn start(&self, command: Exec) -> io::Result<(Job, Pid)> {
        let mut active = self
            .0
            .lock()
            .map_err(|_| io::Error::other("probe state unavailable"))?;
        if active.closed || active.groups.len() >= PROBE_LIMIT {
            return Err(io::Error::other("probe unavailable"));
        }
        let job = command
            .setpgid()
            .stdout(Redirection::Pipe)
            .stderr(Redirection::Pipe)
            .start()?;
        let pid = i32::try_from(job.pid())
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::other("missing probe pid"))?;
        active.groups.push(pid);
        drop(active);
        Ok((job, pid))
    }
    pub(crate) fn run(&self, command: Exec, limit: Duration) -> io::Result<Output> {
        let (mut job, pid) = self.start(command)?;
        let result = capture(&mut job, Instant::now() + limit);
        let mut active = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let group = active
            .groups
            .iter()
            .position(|p| *p == pid)
            .map(|i| active.groups.swap_remove(i));
        drop(active);
        if result.is_err() {
            if let Some(group) = group {
                let _ = kill_process_group(group, Signal::KILL);
            }
            let _ = job.wait();
        }
        result
    }
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "probe timed out")
}

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .ok_or_else(timed_out)
}

fn capture(job: &mut Job, deadline: Instant) -> io::Result<Output> {
    let mut stdout = CappedOutput::new(deadline);
    let mut stderr = CappedOutput::new(deadline);
    job.communicate()?
        .limit_time(remaining(deadline)?)
        .read_to(&mut stdout, &mut stderr)
        .map_err(|error| match error.kind() {
            io::ErrorKind::TimedOut => timed_out(),
            _ => error,
        })?;
    let status = job
        .wait_timeout(remaining(deadline)?)?
        .ok_or_else(timed_out)?
        .into_raw()
        .ok_or_else(|| io::Error::other("probe exit status unavailable"))?;
    Ok(Output {
        status: ExitStatus::from_raw(status),
        stdout: stdout.bytes,
        stderr: stderr.bytes,
    })
}

struct CappedOutput {
    deadline: Instant,
    bytes: Vec<u8>,
}

impl CappedOutput {
    fn new(deadline: Instant) -> Self {
        Self {
            deadline,
            bytes: Vec::new(),
        }
    }
}

impl Write for CappedOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        remaining(self.deadline)?;
        if self.bytes.len() + bytes.len() > MAX_OUTPUT {
            return Err(io::Error::other("probe output exceeds 16 MiB"));
        }
        self.bytes.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
