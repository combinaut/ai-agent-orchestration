pub(crate) mod architect;
mod caller;
mod claude;
pub(crate) mod close;
pub(crate) mod coordinator;
pub(crate) mod gemini;
mod git;
pub(crate) mod initiative;
mod ledger;
pub(crate) mod listing;
pub(crate) mod lock;
pub(crate) mod pane;
pub(crate) mod recycle;
pub(crate) mod signals;
pub(crate) mod start;
pub(crate) mod title;
pub(crate) mod todo;
use crate::domain::{
    agents::{Error, Herdr, Result},
    settings::Values,
};
pub(crate) use caller::identity;
use serde_json::Value;
use std::{
    env, io,
    time::{Duration, Instant},
};
use subprocess::{Exec, ExitStatus, Job, Redirection};

pub(crate) fn herdr_binary(fallback: impl FnOnce() -> Option<String>) -> String {
    env::var("HERDR_BIN_PATH")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| fallback().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "herdr".into())
}

pub(crate) struct Client {
    pub(crate) bin: String,
    pub(crate) deadline: Option<Instant>,
}

impl Client {
    pub(crate) fn new(values: &Values, deadline: Option<Instant>) -> Self {
        Self {
            bin: herdr_binary(|| Some(values["ORCH_HERDR_BIN"].clone())),
            deadline,
        }
    }
}
impl Herdr for Client {
    fn run(&self, args: &[String]) -> Result<()> {
        let status = std::process::Command::new(&self.bin).args(args).status()?;
        if !status.success() {
            return Err(Error::Message(format!("Herdr failed: {status}")));
        }
        Ok(())
    }
    fn query(&self, args: &[&str]) -> Result<Value> {
        self.query_for(args, remaining(self.deadline))
    }
}
impl Client {
    fn run_quiet(&self, args: &[&str]) -> Result<()> {
        let mut job = Exec::cmd(&self.bin)
            .args(args.iter().copied())
            .stdout(Redirection::Null)
            .stderr(Redirection::Null)
            .start()?;
        let status = wait_for(&mut job, remaining(self.deadline))?;
        if !status.success() {
            return Err(Error::Message(format!("command failed: {status}")));
        }
        Ok(())
    }

    pub(crate) fn query_for(&self, args: &[&str], timeout: Duration) -> Result<Value> {
        let data = read_for(Exec::cmd(&self.bin).args(args.iter().copied()), timeout)?;
        let mut value: Value = serde_json::from_slice(&data)?;
        value
            .get_mut("result")
            .map(Value::take)
            .ok_or(Error::Invalid("missing Herdr result"))
    }
}

fn read(command: Exec, deadline: Option<Instant>) -> Result<Vec<u8>> {
    read_for(command, remaining(deadline))
}
fn read_for(command: Exec, timeout: Duration) -> Result<Vec<u8>> {
    let mut job = command
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Null)
        .start()?;
    let end = Instant::now() + timeout;
    let output = job
        .communicate()?
        .limit_size(8 * 1024 * 1024)
        .limit_time(timeout)
        .read();
    if output.is_err()
        || output
            .as_ref()
            .is_ok_and(|(s, _)| s.len() >= 8 * 1024 * 1024)
    {
        let _ = job.kill();
        output?;
        return Err(Error::Invalid("oversized command response"));
    }
    let status = wait_for(&mut job, end.saturating_duration_since(Instant::now()))?;
    if !status.success() {
        if serde_json::from_slice::<Value>(&output?.0)
            .is_ok_and(|v| v["error"]["code"] == "agent_not_found")
        {
            return Ok(br#"{"result":{}}"#.to_vec());
        }
        return Err(Error::Message(format!("command failed: {status}")));
    }
    Ok(output?.0)
}

fn wait_for(job: &mut Job, timeout: Duration) -> Result<ExitStatus> {
    let Some(status) = job.wait_timeout(timeout)? else {
        let _ = job.kill();
        return Err(io::Error::from(io::ErrorKind::TimedOut).into());
    };
    Ok(status)
}

fn remaining(deadline: Option<Instant>) -> Duration {
    let limit = Duration::from_secs(5);
    deadline.map_or(limit, |end| {
        end.saturating_duration_since(Instant::now()).min(limit)
    })
}

pub(crate) fn composer(pane: &str) -> Result<Option<String>> {
    let client = Client::new(&super::settings::values()?, None);
    let command =
        Exec::cmd(client.bin).args(["pane", "read", pane, "--source", "visible", "--ansi"]);
    let bytes = read_for(command, Duration::from_secs(10))?;
    let screen = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid("invalid pane output"))?;
    Ok(crate::domain::agents::composer::typed(screen))
}
