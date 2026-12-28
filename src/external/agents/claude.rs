use super::{Client, Error, Herdr, Result, command};
use crate::domain::agents::first_run::claude_trust;
use std::time::Duration;
use subprocess::Exec;

pub(super) struct Session<'a> {
    pub name: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
    pub remote: bool,
    pub close_on_failure: bool,
}

#[derive(Debug)]
pub(crate) enum Readiness {
    Ready,
    NeedsTrust,
}

pub(crate) fn trust_notice(pane: &str, folder: &str) -> String {
    let folder = folder.replace('\r', "\\r").replace('\n', "\\n");
    format!(
        "Pane {pane}: Claude asks whether you trust {folder}. Answer in that window to continue."
    )
}

pub(super) fn start(
    client: &Client,
    agent: &str,
    pane: &str,
    session: &Session<'_>,
    prompt: &str,
    instructions: Option<&str>,
) -> Result<Readiness> {
    let mut args = vec![
        "agent",
        "start",
        agent,
        "--kind",
        "claude",
        "--pane",
        pane,
        "--",
        "--model",
        session.model,
    ];
    if !session.effort.is_empty() {
        args.extend(["--effort", session.effort]);
    }
    args.extend(["--name", session.name]);
    if session.remote {
        args.extend(["--remote-control", session.name]);
    }
    if let Some(instructions) = instructions {
        args.extend(["--append-system-prompt", instructions]);
    }
    args.push(prompt);
    match client.query_for(&args, Duration::from_secs(35)) {
        Ok(_) => Ok(Readiness::Ready),
        Err(error) if error.herdr_code("agent_not_ready") && asks_trust(client, pane) => {
            Ok(Readiness::NeedsTrust)
        }
        Err(error) if session.close_on_failure => launch_error(client, pane, &error),
        Err(error) => Err(Error::Message(format!(
            "cannot start Claude in {pane}: {error}"
        ))),
    }
}

fn asks_trust(client: &Client, pane: &str) -> bool {
    let read = Exec::cmd(&client.bin).args([
        "pane", "read", pane, "--source", "visible", "--format", "text",
    ]);
    command::read(read, Duration::from_secs(5))
        .is_ok_and(|frame| claude_trust(&String::from_utf8_lossy(&frame)))
}

fn launch_error(client: &impl Herdr, pane: &str, error: &Error) -> Result<Readiness> {
    let failure = Error::Message(format!("cannot start Claude in {pane}: {error}"));
    match client.query(&["agent", "get", pane]) {
        Ok(row) if row["agent"]["pane_id"] == pane && row["agent"]["agent"] == "claude" => {
            Ok(Readiness::Ready)
        }
        Ok(row) if row.is_object() && row["agent"].is_null() => {
            Err(close_failed_pane(client, pane, failure))
        }
        _ => Err(failure),
    }
}

pub(super) fn close_failed_pane(client: &impl Herdr, pane: &str, error: Error) -> Error {
    match client.query(&["pane", "close", pane]) {
        Ok(_) => error,
        Err(cleanup) => Error::Message(format!("{error}; cannot close {pane}: {cleanup}")),
    }
}

#[cfg(test)]
mod tests;
