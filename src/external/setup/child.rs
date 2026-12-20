use rustix::{
    event::{PollFd, PollFlags, poll},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    io::{self, Read},
    os::unix::process::CommandExt,
    process::{Child, Command, Output, Stdio},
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
    let result = capture(&mut child, Instant::now() + limit);
    if result.is_err() {
        let _ = kill_process_group(Pid::from_child(&child), Signal::KILL);
        let _ = child.kill();
        child.wait()?;
    }
    result
}

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "probe timed out"))
}

fn drain(stream: &mut impl Read, bytes: &mut Vec<u8>) -> io::Result<bool> {
    let mut buffer = [0; 8192];
    let count = stream.read(&mut buffer)?;
    if bytes.len() + count > MAX_OUTPUT {
        return Err(io::Error::other("probe output exceeds 16 MiB"));
    }
    bytes.extend_from_slice(&buffer[..count]);
    Ok(count == 0)
}

fn ready(
    out: Option<&std::process::ChildStdout>,
    err: Option<&std::process::ChildStderr>,
    deadline: Instant,
) -> io::Result<(bool, bool)> {
    let mut pipes = Vec::with_capacity(2);
    if let Some(pipe) = out {
        pipes.push(PollFd::new(pipe, PollFlags::IN));
    }
    if let Some(pipe) = err {
        pipes.push(PollFd::new(pipe, PollFlags::IN));
    }
    let timeout = remaining(deadline)?.try_into().map_err(io::Error::other)?;
    poll(&mut pipes, Some(&timeout))?;
    let readable = |pipe: &PollFd<'_>| !pipe.revents().is_empty();
    Ok((
        out.is_some() && pipes.first().is_some_and(readable),
        err.is_some() && pipes.last().is_some_and(readable),
    ))
}

fn capture(child: &mut Child, deadline: Instant) -> io::Result<Output> {
    let mut out = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no stdout"))?;
    let mut err = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("no stderr"))?;
    let (mut stdout, mut stderr) = (vec![], vec![]);
    let (mut done_out, mut done_err) = (false, false);
    while !(done_out && done_err) {
        let (ready_out, ready_err) = ready(
            (!done_out).then_some(&out),
            (!done_err).then_some(&err),
            deadline,
        )?;
        if ready_out {
            done_out = drain(&mut out, &mut stdout)?;
        }
        if ready_err {
            done_err = drain(&mut err, &mut stderr)?;
        }
    }
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Output {
                status,
                stdout,
                stderr,
            });
        }
        std::thread::sleep(remaining(deadline)?.min(Duration::from_millis(1)));
    }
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
    fn drains_both_pipes() {
        let result =
            run(Command::new("sh").args(["-c", "head -c 131072 /dev/zero >&2; echo ok"])).unwrap();
        assert_eq!(result.stderr.len(), 131_072);
        assert_eq!(result.stdout, b"ok\n");
    }
}
