pub(crate) mod architect;
mod caller;
pub(crate) mod claude;
pub(crate) mod close;
mod command;
pub(crate) mod coordinator;
pub(crate) mod gemini;
mod git;
pub(crate) mod initiative;
mod ledger;
pub(crate) mod listing;
pub(crate) mod lock;
pub(crate) mod pane;
pub(crate) mod questions;
pub(crate) mod recycle;
pub(crate) mod restore;
pub(crate) mod signals;
pub(crate) mod start;
pub(crate) mod title;
pub(crate) mod todo;
use crate::domain::{
    agents::{Error, Herdr, Result, name_format::NameFormat},
    settings::Values,
};
pub(crate) use caller::identity;
use serde_json::Value;
use std::{
    env, io,
    time::{Duration, Instant},
};
use subprocess::Exec;

pub(crate) fn herdr_binary(fallback: impl FnOnce() -> Option<String>) -> String {
    env::var("HERDR_BIN_PATH")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| fallback().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "herdr".into())
}

pub(crate) struct Client {
    pub(crate) format: NameFormat,
    pub(crate) bin: String,
    pub(crate) deadline: Option<Instant>,
    pub(crate) limit: Duration,
}

impl Client {
    pub(crate) fn new(values: &Values, deadline: Option<Instant>) -> Self {
        let mut client = Self::with_bin(
            herdr_binary(|| Some(values["ORCH_HERDR_BIN"].clone())),
            deadline,
        );
        client.format = NameFormat::settings(values).unwrap_or_default();
        client
    }

    pub(crate) fn with_bin(bin: String, deadline: Option<Instant>) -> Self {
        Self {
            bin,
            deadline,
            limit: DEFAULT_LIMIT,
            format: NameFormat::default(),
        }
    }

    fn timeout(&self) -> Duration {
        remaining(self.deadline, self.limit)
    }
}
impl Herdr for Client {
    fn name_format(&self) -> NameFormat {
        self.format.clone()
    }
    fn run(&self, args: &[String]) -> Result<()> {
        self.run_output(args)
    }
    fn query(&self, args: &[&str]) -> Result<Value> {
        self.query_for(args, self.timeout())
    }
}
impl Client {
    pub(crate) fn query_for(&self, args: &[&str], timeout: Duration) -> Result<Value> {
        let data = match command::read(Exec::cmd(&self.bin).args(args.iter().copied()), timeout) {
            Err(error)
                if args.starts_with(&["agent", "get"]) && error.herdr_code("agent_not_found") =>
            {
                return Ok(serde_json::json!({}));
            }
            result => result?,
        };
        let mut value: Value = serde_json::from_slice(&data)?;
        value
            .get_mut("result")
            .map(Value::take)
            .ok_or(Error::Invalid("missing Herdr result"))
    }
}

fn read(command: Exec, deadline: Option<Instant>) -> Result<Vec<u8>> {
    command::read(command, remaining(deadline, DEFAULT_LIMIT))
}

const DEFAULT_LIMIT: Duration = Duration::from_secs(5);

fn remaining(deadline: Option<Instant>, limit: Duration) -> Duration {
    deadline.map_or(limit, |end| {
        end.saturating_duration_since(Instant::now()).min(limit)
    })
}

pub(crate) fn composer(pane: &str) -> Result<Option<String>> {
    let client = Client::new(&super::settings::values()?, None);
    composer_for(&client, pane)
}

pub(crate) fn repair(pane: &str) -> Result<()> {
    use crate::domain::agents::{architect::live_architect, start::valid_pane};
    let settings = super::settings::values()?;
    if settings["ORCH_REMOTE_CONTROL_ARCHITECTS"] != "1" || !valid_pane(pane) {
        return Err(Error::Refused(
            "Remote Control disabled or invalid pane".into(),
        ));
    }
    let client = Client::new(&settings, None);
    let mut list = client.query(&["agent", "list"])?;
    let agent = list["agents"]
        .as_array_mut()
        .and_then(|rows| rows.iter_mut().find(|row| row["pane_id"] == pane))
        .ok_or(Error::Refused("agent not found".into()))?;
    questions::overlay(std::slice::from_mut(agent));
    if agent["agent"] != "claude"
        || !live_architect(agent, &client.format)
        || !matches!(agent["agent_status"].as_str(), Some("idle" | "done"))
        || composer_for(&client, pane)?.as_deref() != Some("")
        || questions::recorded(pane)?
    {
        return Err(Error::Refused(
            "expected an idle Claude architect with an empty composer and no open question".into(),
        ));
    }
    client.run_quiet(&["agent", "prompt", pane, "/remote-control"])
}

fn composer_for(client: &Client, pane: &str) -> Result<Option<String>> {
    let command =
        Exec::cmd(&client.bin).args(["pane", "read", pane, "--source", "visible", "--ansi"]);
    let bytes = command::read(command, Duration::from_secs(10))?;
    let screen = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid("invalid pane output"))?;
    Ok(crate::domain::agents::composer::typed(screen))
}
