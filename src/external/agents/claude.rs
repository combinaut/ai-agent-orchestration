use super::{Client, Error, Result};
use std::time::Duration;

pub(super) struct Session<'a> {
    pub name: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
    pub remote: bool,
}

pub(super) fn start(
    client: &Client,
    agent: &str,
    pane: &str,
    session: &Session<'_>,
    prompt: &str,
) -> Result<()> {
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
    args.push(prompt);
    client
        .query_for(&args, Duration::from_secs(35))
        .map_err(|e| Error::Message(format!("cannot start Claude in {pane}: {e}")))?;
    Ok(())
}
