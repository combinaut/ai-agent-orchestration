use super::{Client, Error, Exec, Redirection, Result, remaining, wait_for};
use std::{io, time::Instant};

const STDERR_LIMIT: usize = 4096;

#[derive(Default)]
struct Stderr {
    bytes: Vec<u8>,
    truncated: bool,
}

impl io::Write for Stderr {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let keep = bytes.len().min(STDERR_LIMIT - self.bytes.len());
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
        let mut job = Exec::cmd(&self.bin)
            .args(args.iter().copied())
            .stdout(Redirection::Null)
            .stderr(Redirection::Pipe)
            .start()?;
        let timeout = remaining(self.deadline);
        let end = Instant::now() + timeout;
        let mut stderr = Stderr::default();
        let output = job
            .communicate()
            .and_then(|comm| comm.limit_time(timeout).read_to(io::sink(), &mut stderr));
        if let Err(err) = output {
            let _ = job.kill();
            return Err(err.into());
        }
        let status = wait_for(&mut job, end.saturating_duration_since(Instant::now()))?;
        if status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&stderr.bytes);
        let reason = text.trim();
        let message = if reason.is_empty() {
            format!("command failed: {status}")
        } else {
            let suffix = if stderr.truncated { " …" } else { "" };
            format!("command failed: {status}: {reason}{suffix}")
        };
        Err(Error::Message(message))
    }
}

#[cfg(test)]
mod tests {
    use super::{Client, STDERR_LIMIT};

    #[test]
    fn quiet_command_drains_stderr_and_reports_a_bounded_reason() {
        let client = Client {
            bin: "/bin/sh".into(),
            deadline: None,
        };
        let noisy = "printf 'Herdr refused: %100000s trailer' '' >&2";
        client.run_quiet(&["-c", noisy]).unwrap();
        let error = client
            .run_quiet(&["-c", &format!("{noisy}; exit 7")])
            .unwrap_err()
            .to_string();
        assert!(error.contains("7: Herdr refused"), "{error}");
        assert!(!error.contains("trailer"));
        assert!(error.len() <= STDERR_LIMIT + 64);
        assert!(error.ends_with('…'));
    }
}
