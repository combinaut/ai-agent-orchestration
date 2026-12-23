use super::{Client, Error, Exec, Result, remaining};
use serde_json::Value;
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};
use subprocess::{ExitStatus, Job, Redirection};

const STDERR_LIMIT: usize = 4096;
const STDOUT_LIMIT: usize = 8 * 1024 * 1024;

struct Capture {
    bytes: Vec<u8>,
    limit: usize,
    truncated: bool,
}

impl Capture {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            limit,
            truncated: false,
        }
    }
}

impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let keep = bytes.len().min(self.limit - self.bytes.len());
        self.bytes.extend_from_slice(&bytes[..keep]);
        self.truncated |= keep < bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Client {
    pub(super) fn run_quiet(&self, args: &[&str]) -> Result<()> {
        let command = Exec::cmd(&self.bin).args(args.iter().copied());
        execute(command, Some(remaining(self.deadline)), 0)?;
        Ok(())
    }

    pub(super) fn run_output(&self, args: &[String]) -> Result<()> {
        let command = Exec::cmd(&self.bin).args(args);
        let (out, err) = execute(command, None, STDOUT_LIMIT)?;
        io::stdout().write_all(&out)?;
        io::stderr().write_all(&err)?;
        Ok(())
    }
}

pub(super) fn read(command: Exec, timeout: Duration) -> Result<Vec<u8>> {
    execute(command, Some(timeout), STDOUT_LIMIT).map(|(out, _)| out)
}

fn execute(
    command: Exec,
    timeout: Option<Duration>,
    stdout_limit: usize,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut job = command
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .start()?;
    let end = timeout.map(|timeout| Instant::now() + timeout);
    let mut stdout = Capture::new(stdout_limit.max(STDERR_LIMIT));
    let mut stderr = Capture::new(STDERR_LIMIT);
    let status = collect(&mut job, end, &mut stdout, &mut stderr)?;
    if !status.success() {
        return Err(failure(status, &stdout, &stderr));
    }
    if stdout_limit != 0 && (stdout.truncated || stdout.bytes.len() >= stdout_limit) {
        return Err(Error::Invalid("oversized command response"));
    }
    Ok((stdout.bytes, stderr.bytes))
}

fn collect(
    job: &mut Job,
    deadline: Option<Instant>,
    stdout: &mut Capture,
    stderr: &mut Capture,
) -> Result<ExitStatus> {
    let result = job
        .communicate()
        .and_then(|mut comm| match deadline {
            Some(end) => comm.limit_time(time_left(end)).read_to(stdout, stderr),
            None => comm.read_to(stdout, stderr),
        })
        .and_then(|()| match deadline {
            Some(end) => job.wait_timeout(time_left(end)),
            None => job.wait().map(Some),
        });
    match result {
        Ok(Some(status)) => Ok(status),
        pending => {
            let _ = job.kill();
            let _ = job.wait();
            Err(pending
                .err()
                .unwrap_or_else(|| io::Error::from(io::ErrorKind::TimedOut))
                .into())
        }
    }
}

fn time_left(end: Instant) -> Duration {
    end.saturating_duration_since(Instant::now())
}

fn failure(status: ExitStatus, stdout: &Capture, stderr: &Capture) -> Error {
    let json = [stderr, stdout]
        .into_iter()
        .filter(|output| !output.truncated)
        .filter_map(|output| serde_json::from_slice::<Value>(&output.bytes).ok())
        .find_map(|mut json| json.get_mut("error").map(Value::take));
    let code = json
        .as_ref()
        .and_then(|err| err["code"].as_str())
        .map(str::to_owned);
    let fallback = String::from_utf8_lossy(&stderr.bytes);
    let reason = json
        .as_ref()
        .and_then(|err| err["message"].as_str())
        .filter(|reason| !reason.trim().is_empty());
    let suffix = if reason.is_none() && stderr.truncated {
        " …"
    } else {
        ""
    };
    let reason = reason.unwrap_or(&fallback).trim();
    let message = if reason.is_empty() {
        format!("command failed: {status}{suffix}")
    } else {
        format!("command failed: {status}: {reason}{suffix}")
    };
    Error::Herdr { code, message }
}

#[cfg(test)]
mod tests;
