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
    instructions: Option<&str>,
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
    if let Some(instructions) = instructions {
        args.extend(["--append-system-prompt", instructions]);
    }
    args.push(prompt);
    client.query_for(&args, Duration::from_secs(35))?;
    Ok(())
}

pub(super) fn launch_error(pane: &str, error: &Error) -> Error {
    Error::Message(format!("cannot start Claude in {pane}: {error}"))
}
