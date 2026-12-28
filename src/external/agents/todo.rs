use super::{Error, Herdr, Result, Values, env, io, pane};
use crate::domain::agents::{start::valid_pane, text};
use serde_json::Value;
use std::path::Path;

const UNKNOWN: Error = Error::Invalid("cannot move to-do pane without caller and tab ids");

pub(crate) fn place(client: &impl Herdr, settings: &Values, home: &Path) -> Result<()> {
    let list = client.query(&["pane", "list"])?;
    let rows = list["panes"]
        .as_array()
        .ok_or(Error::Invalid("missing panes"))?;
    let views: Vec<_> = rows.iter().filter(|r| r["label"] == "To-do").collect();
    if settings["ORCH_HERDR_TODO_PANE"] == "0" {
        return disable(client, &views, settings, home);
    }
    let caller = env::var("HERDR_PANE_ID").unwrap_or_default();
    if !views.is_empty() {
        return reuse(client, &caller, rows, &views);
    }
    if !valid_pane(&caller) {
        return Err(Error::Unavailable("HERDR_PANE_ID is required"));
    }
    split(client, settings, home, &caller)
}
fn command() -> Result<String> {
    let exe = env::current_exe()?;
    let path = exe
        .to_str()
        .ok_or(Error::Invalid("invalid executable path"))?;
    Ok(shlex::try_join([path, "todo", "--follow"]).map_err(io::Error::other)?)
}

pub(super) fn restart(client: &impl Herdr, id: &str) -> Result<()> {
    run(client, &["pane", "run", id, &command()?])
}

fn split(client: &impl Herdr, settings: &Values, home: &Path, caller: &str) -> Result<()> {
    let result = client.query(&[
        "pane",
        "split",
        caller,
        "--direction",
        "right",
        "--no-focus",
    ])?;
    let id = text(&result["pane"], "pane_id");
    if !valid_pane(id) {
        return Err(Error::Invalid("missing split pane"));
    }
    let launch = restart(client, id).and_then(|()| run(client, &["pane", "rename", id, "To-do"]));
    if launch.is_err() {
        pane::close(client, id, settings, home)?;
    }
    launch
}

fn run(client: &impl Herdr, args: &[&str]) -> Result<()> {
    client.run(&args.iter().map(ToString::to_string).collect::<Vec<_>>())
}

fn reuse(client: &impl Herdr, caller: &str, rows: &[Value], views: &[&Value]) -> Result<()> {
    let tab = rows
        .iter()
        .find(|r| r["pane_id"] == caller && valid_pane(caller))
        .map(|r| text(r, "tab_id"))
        .filter(|s| !s.is_empty())
        .ok_or(UNKNOWN)?;
    if let Some(view) = views.iter().find(|v| v["tab_id"] == tab) {
        println!("to-do pane already open: {}", text(view, "pane_id"));
        return Ok(());
    }
    let id = text(views[0], "pane_id");
    if text(views[0], "tab_id").is_empty() || !valid_pane(id) {
        return Err(UNKNOWN);
    }
    run(
        client,
        &[
            "pane",
            "move",
            id,
            "--tab",
            tab,
            "--target-pane",
            caller,
            "--split",
            "right",
            "--no-focus",
        ],
    )
    .map_err(|e| Error::Message(format!("failed to move to-do pane: {id}: {e}")))
}

fn disable(client: &impl Herdr, views: &[&Value], settings: &Values, home: &Path) -> Result<()> {
    let mut errors = Vec::new();
    for view in views {
        let id = text(view, "pane_id");
        if let Err(e) = pane::close(client, id, settings, home) {
            errors.push(format!("failed to close to-do pane: {id}: {e}"));
        }
    }
    if !errors.is_empty() {
        return Err(Error::Message(errors.join("\n")));
    }
    println!("to-do pane is off");
    Ok(())
}
