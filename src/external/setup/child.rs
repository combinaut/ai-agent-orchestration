use rustix::{
    event::{PollFd, PollFlags, poll},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    io::{self, Read},
    os::{fd::AsFd, unix::process::CommandExt},
    process::{Child, Command, ExitStatus, Output, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(10);
const MAX_OUTPUT: usize = 16 * 1024 * 1024;

pub(super) fn run(command: &mut Command) -> io::Result<Output> {
    execute(command, LIMIT).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("{}: {e}", command.get_program().to_string_lossy()),
        )
    })
}

fn execute(command: &mut Command, limit: Duration) -> io::Result<Output> {
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let deadline = Instant::now() + limit;
    let (stdout, stderr) = capture(&mut child, deadline).inspect_err(|_| {
        terminate(&child);
        let _ = child.wait();
    })?;
    let status = wait_until(&mut child, deadline)?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn terminate(child: &Child) {
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "probe timed out")
}

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .ok_or_else(timed_out)
}

fn drain(source: &mut Option<impl Read>, bytes: &mut Vec<u8>) -> io::Result<()> {
    let Some(stream) = source else { return Ok(()) };
    let mut buffer = [0; 8192];
    let count = stream.read(&mut buffer)?;
    if count == 0 {
        *source = None;
    } else if bytes.len() + count > MAX_OUTPUT {
        return Err(io::Error::other("probe output exceeds 16 MiB"));
    } else {
        bytes.extend_from_slice(&buffer[..count]);
    }
    Ok(())
}

fn events(
    out: Option<&impl AsFd>,
    err: Option<&impl AsFd>,
    deadline: Instant,
) -> io::Result<(PollFlags, PollFlags)> {
    let mut pipes = [
        out.map(|p| PollFd::new(p, PollFlags::IN)),
        err.map(|p| PollFd::new(p, PollFlags::IN)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let timeout = remaining(deadline)?.try_into().map_err(io::Error::other)?;
    poll(&mut pipes, Some(&timeout))?;
    let mut events = pipes.iter().map(PollFd::revents);
    let mut next = |present| {
        if present {
            events.next().unwrap_or_else(PollFlags::empty)
        } else {
            PollFlags::empty()
        }
    };
    Ok((next(out.is_some()), next(err.is_some())))
}

fn capture(child: &mut Child, deadline: Instant) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let (mut out, mut err) = (child.stdout.take(), child.stderr.take());
    let (mut stdout, mut stderr) = (vec![], vec![]);
    while out.is_some() || err.is_some() {
        let (out_events, err_events) = events(out.as_ref(), err.as_ref(), deadline)?;
        if !out_events.is_empty() {
            drain(&mut out, &mut stdout)?;
        }
        if !err_events.is_empty() {
            drain(&mut err, &mut stderr)?;
        }
    }
    Ok((stdout, stderr))
}

fn wait_error(error: mpsc::RecvTimeoutError) -> io::Error {
    match error {
        mpsc::RecvTimeoutError::Timeout => timed_out(),
        mpsc::RecvTimeoutError::Disconnected => io::Error::other("probe waiter disconnected"),
    }
}

fn wait_until(child: &mut Child, deadline: Instant) -> io::Result<ExitStatus> {
    let group = Pid::from_child(child);
    let (send, receive) = mpsc::sync_channel(1);
    let wait = thread::scope(|scope| {
        let waiting = &mut *child;
        thread::Builder::new().spawn_scoped(scope, move || {
            let _ = send.send(waiting.wait());
        })?;
        let result = remaining(deadline)
            .and_then(|timeout| receive.recv_timeout(timeout).map_err(wait_error));
        if result.is_err() {
            let _ = kill_process_group(group, Signal::KILL);
        }
        Ok::<_, io::Error>(result.and_then(|status| status))
    });
    wait.inspect_err(|_| {
        terminate(child);
        let _ = child.wait();
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuck_probe_times_out() {
        let error = execute(
            Command::new("sh").args(["-c", "while :; do :; done"]),
            Duration::from_millis(20),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn probe_without_pipes_still_times_out() {
        let error = execute(
            Command::new("sh").args(["-c", "exec >&- 2>&-; while :; do :; done"]),
            Duration::from_millis(20),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn drains_both_pipes() {
        let result =
            run(Command::new("sh").args(["-c", "head -c 131072 /dev/zero >&2; echo ok"])).unwrap();
        assert_eq!(result.stderr.len(), 131_072);
        assert_eq!(result.stdout, b"ok\n");
    }
}
