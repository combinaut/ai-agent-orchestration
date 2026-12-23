use super::{Client, Error, Herdr, Result, Values, claude, lock};
use crate::domain::agents::{
    architect::{Names, check_workspace},
    start::valid_pane,
    text,
};
use serde_json::Value;
use std::{fs, path::Path};

pub(crate) fn start(
    names: &Names,
    area: &str,
    cwd: &Path,
    workspace: Option<&str>,
    state: &Path,
    values: &Values,
) -> Result<String> {
    let model = values["ORCH_ARCHITECT_MODEL"].trim();
    if model.is_empty() || model.starts_with('<') {
        return Err(Error::Usage("set models.architect (ORCH_ARCHITECT_MODEL)"));
    }
    let session = claude::Session {
        name: &names.session,
        model,
        effort: &values["ORCH_ARCHITECT_EFFORT"],
        remote: values["ORCH_REMOTE_CONTROL_ARCHITECTS"] == "1",
    };
    let cwd = cwd.to_str().ok_or(Error::Usage("cwd must be UTF-8"))?;
    fs::create_dir_all(state)?;
    let _guard = lock::shared(&state.join("architect.lock"))?;
    let client = Client::new(values, None);
    let listing = client.query(&["agent", "list"])?;
    let owner = names.owner(&listing)?;
    if workspace.is_some_and(|id| !valid_pane(id) || id == owner) {
        return Err(Error::Usage("choose an architect workspace id"));
    }
    if let Some(space) = workspace {
        check_workspace(&listing, space)?;
    }
    launch(&client, names, area, cwd, workspace, owner, &session)
}

fn launch(
    client: &Client,
    names: &Names,
    area: &str,
    cwd: &str,
    workspace: Option<&str>,
    owner: &str,
    session: &claude::Session<'_>,
) -> Result<String> {
    let opened = open(client, names, cwd, workspace)?;
    let pane = id(&opened["root_pane"], "pane_id")?;
    let space = workspace.unwrap_or(text(&opened["workspace"], "workspace_id"));
    if let Err(error) = prepare(
        client,
        names,
        &opened,
        pane,
        space,
        owner,
        workspace.is_some(),
    ) {
        return Err(close_failed_pane(client, pane, error));
    }
    let prompt = format!(
        "/architect {area}\n\nRun this command as a standalone Bash call from your own environment before reporting ready:\norch bind-self --output ~/.claude/coordinator/watchers/bindings/architect-{space}.json\nConfirm the binding to Coordinator and verify a native round-trip."
    );
    if let Err(error) = claude::start(client, &names.agent, pane, session, &prompt) {
        return Err(launch_error(client, pane, &error));
    }
    Ok(pane.into())
}

fn launch_error(client: &impl Herdr, pane: &str, error: &Error) -> Error {
    let definite = matches!(error, Error::Message(_));
    let failure = claude::launch_error(pane, error);
    if !definite
        && !matches!(client.query(&["agent", "get", pane]), Ok(row) if row.is_object() && row["agent"].is_null())
    {
        return failure;
    }
    close_failed_pane(client, pane, failure)
}

fn close_failed_pane(client: &impl Herdr, pane: &str, error: Error) -> Error {
    match client.query(&["pane", "close", pane]) {
        Ok(_) => error,
        Err(cleanup) => Error::Message(format!("{error}; cannot close {pane}: {cleanup}")),
    }
}

#[cfg(test)]
mod tests;

fn open(client: &Client, names: &Names, cwd: &str, workspace: Option<&str>) -> Result<Value> {
    let mut args = match workspace {
        Some(space) => vec![
            "tab",
            "create",
            "--workspace",
            space,
            "--label",
            &names.session,
        ],
        None => vec!["workspace", "create", "--label", &names.area],
    };
    args.extend(["--cwd", cwd, "--no-focus"]);
    client.query(&args)
}

fn prepare(
    client: &Client,
    names: &Names,
    opened: &Value,
    pane: &str,
    space: &str,
    owner: &str,
    existing: bool,
) -> Result<()> {
    if !valid_pane(space) {
        return Err(Error::Invalid("missing Herdr workspace id"));
    }
    if existing {
        client.query(&["workspace", "rename", space, &names.area])?;
    } else {
        let tab = id(&opened["tab"], "tab_id")?;
        client.query(&["tab", "rename", tab, &names.session])?;
    }
    client.query(&[
        "pane",
        "report-metadata",
        pane,
        "--source",
        "orchestrate",
        "--token",
        "role=architect",
    ])?;
    client.query(&[
        "workspace",
        "report-metadata",
        space,
        "--source",
        "orchestrate",
        "--token",
        &format!("owner={owner}"),
    ])?;
    Ok(())
}

fn id<'a>(row: &'a Value, key: &str) -> Result<&'a str> {
    row[key]
        .as_str()
        .filter(|id| valid_pane(id))
        .ok_or(Error::Invalid("missing Herdr layout id"))
}
