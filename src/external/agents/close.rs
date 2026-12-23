use super::{Error, Herdr, Result, Values, env, gemini, git, pane};
mod resume;
use crate::{
    domain::agents::{close, start::valid_pane},
    external::{publish, status_file},
};
use std::path::Path;

fn lookup(
    client: &impl Herdr,
    pane: &str,
    own: &str,
    workspace: &str,
    home: &Path,
) -> Result<close::Worker> {
    close::check_target(pane, own, workspace)?;
    let caller = client.query(&["agent", "get", own])?;
    let name = close::caller(own, &caller["agent"], workspace)?;
    let agent = &client.query(&["agent", "get", pane])?["agent"];
    let id = close::worker_workspace(pane, agent)?;
    let row = client.query(&["workspace", "get", id])?;
    let mut worker = close::facts(name, pane, workspace, agent, &row["workspace"])?;
    if worker.kind == "agy" && worker.session.is_some() {
        worker.session =
            gemini::conversation::resolve(home, Path::new(&worker.tree)).or(worker.session);
    } else if worker.session.is_none() && agent["pane_id"] == pane {
        worker.session = resume::mapped(client, pane, &worker.kind, home);
    }
    Ok(worker)
}

pub(crate) fn worker(
    client: &impl Herdr,
    id: &str,
    task: &str,
    report: &str,
    settings: &Values,
    home: &Path,
) -> Result<()> {
    if !valid_pane(id) {
        return Err(Error::Argument(format!("not a pane id: {id}")));
    }
    let own = env::var("HERDR_PANE_ID").unwrap_or_default();
    let workspace = env::var("HERDR_WORKSPACE_ID").unwrap_or_default();
    let facts =
        lookup(client, id, &own, &workspace, home).map_err(|e| Error::Refused(e.to_string()))?;
    let stamp = jiff::ZonedDateTime::now()
        .strftime("%F %H:%M %Z")
        .to_string();
    let line = facts.line(&stamp, &git::branch(&facts.tree), task, report);
    pane::close(client, id, settings, home).map_err(|e| {
        eprintln!("{e}");
        Error::Message(format!("{id} was not closed; no recovery line written"))
    })?;
    if facts.session.is_none() {
        eprintln!("WARNING: {id} closed without a verified resume session ID.");
    }
    let dir = status_file::directory(
        &home.join(".claude"),
        &settings["ORCH_USER_TODO_STATUS_DIR"],
    );
    let legacy = [facts.caller];
    status_file::update(&dir, &workspace, &legacy, |path| {
        let old = publish::optional(path)?;
        publish::write(path, &close::append(&old, &line))
    })
    .map_err(|e| {
        Error::Recovery(format!(
            "{id} closed, but the status file is unwritable ({e}); recovery line:\n{line}"
        ))
    })?;
    println!("{line}");
    Ok(())
}
