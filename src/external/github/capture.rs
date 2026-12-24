use super::{Client, Error, Reply, Request, Result, Time};
use rustix::process::{Pid, Signal, kill_process, kill_process_group};
use std::{env, io, path::Path, time::Duration};
use subprocess::{Exec, ExecExt, Job, Redirection};

const CAP: usize = 32 * 1024 * 1024;
const TICK: Duration = Duration::from_millis(100);

impl Client {
    pub(super) fn capture(&self, r: &Request<'_>, holder: &Path) -> Result<Reply> {
        let mut deadline = r.deadline;
        if r.caller == "orch-watch"
            && let Some(end) = env::var("ORCH_SCAN_END")
                .ok()
                .and_then(|s| s.parse::<f64>().ok())
        {
            deadline.mono = deadline.mono.min(end);
        }
        let mut command = Exec::cmd(env::current_exe()?)
            .arg0("orch")
            .arg("__github_supervise")
            .args(r.args)
            .env("GH_DEBUG", "api")
            .env("GITHUB_POLL_HOLDER", holder)
            .env("GITHUB_POLL_STATE", &self.path)
            .env("GITHUB_POLL_DEADLINE", deadline.wall.to_string())
            .env("GITHUB_POLL_MONOTONIC_DEADLINE", deadline.mono.to_string())
            .stdout(Redirection::Pipe)
            .stderr(Redirection::Pipe)
            .setpgid();
        if let Some(bytes) = r.input {
            command = command.stdin(bytes.to_vec());
        } else if r.caller == "pr_tabs_host" {
            command = command.stdin(Redirection::Null);
        }
        self.execute(command, deadline)
    }
    pub(crate) fn read_rest(&self, args: &[String], deadline: Time) -> Result<Reply> {
        let command = Exec::cmd("gh")
            .args(args)
            .stdin(Redirection::Null)
            .stdout(Redirection::Pipe)
            .stderr(Redirection::Pipe)
            .setpgid();
        self.execute(command, deadline)
    }
    fn execute(&self, command: Exec, deadline: Time) -> Result<Reply> {
        self.check(deadline)?;
        self.registered(command.start()?, deadline)
    }
    fn registered(&self, mut job: Job, deadline: Time) -> Result<Reply> {
        let group = i32::try_from(job.pid()).ok().and_then(Pid::from_raw);
        let result = self.collect(&mut job, deadline);
        if result.is_err()
            && let Some(pid) = group
        {
            let _ = kill_process(pid, Signal::TERM);
            let _ = job.wait_timeout(Duration::from_secs(1));
        }
        if let Some(pid) = group {
            let _ = kill_process_group(pid, Signal::KILL);
        }
        if result.is_err() {
            let _ = job.wait_timeout(Duration::from_secs(1));
            job.detach();
        }
        result
    }
    fn collect(&self, job: &mut Job, deadline: Time) -> Result<Reply> {
        let mut reader = job.communicate()?.limit_size(CAP).limit_time(TICK);
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        loop {
            self.check(deadline)?;
            let result = reader.read_to(&mut stdout, &mut stderr);
            if stdout.len() + stderr.len() >= CAP {
                return Err(Error::Message("oversized GitHub response".into()));
            }
            match result {
                Ok(()) => break,
                Err(e) if e.kind() == io::ErrorKind::TimedOut => (),
                Err(e) => return Err(e.into()),
            }
        }
        let status = loop {
            self.check(deadline)?;
            if let Some(status) = job.wait_timeout(TICK)? {
                break status;
            }
        };
        let code = status
            .code()
            .and_then(|n| u8::try_from(n).ok())
            .unwrap_or(1);
        if status.signal().is_some() {
            return Err(self.interrupted(&stderr));
        }
        let stderr = String::from_utf8(stderr).map_err(|e| Error::Message(e.to_string()))?;
        Ok(Reply {
            code,
            stdout,
            stderr,
            limited: false,
        })
    }
}
impl Client {
    fn interrupted(&self, stderr: &[u8]) -> Error {
        if stderr.ends_with(b"gh deadline exceeded\n") {
            return Error::Deadline(self.path.clone());
        }
        Error::Message("GitHub supervisor interrupted".into())
    }
}

#[cfg(test)]
mod tests;
