use super::{Client, Herdr, Result, Values, coordinator, todo};
use crate::{
    domain::agents::{coordinator::idle_shell, start::valid_pane, text},
    external::watch,
    paths::Paths,
};
use std::time::{Duration, Instant};

pub(super) fn resume(client: &Client, values: &Values, id: &str) -> Result<()> {
    if values["ORCH_HERDR_TODO_PANE"] != "0" {
        restore_todo(client)?;
    }
    let paths = Paths::from_env().map_err(|e| super::Error::Message(e.to_string()))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let mut data = client.query(&["agent", "list"])?;
        let Some(rows) = data["agents"].as_array_mut() else {
            return Ok(());
        };
        super::questions::overlay(rows);
        let Some(row) = rows.iter().find(|r| r["pane_id"] == id) else {
            return Ok(());
        };
        let session = text(&row["agent_session"], "value");
        if row["agent_status"] == "idle"
            && row["agent"] == "claude"
            && !session.is_empty()
            && watch::native::ready(&paths, session)
            && super::composer_for(client, id)?.as_deref() == Some("")
        {
            return watch::native::resume(&paths, session)
                .map_err(|e| super::Error::Message(e.to_string()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn restore_todo(client: &Client) -> Result<()> {
    let list = client.query(&["pane", "list"])?;
    let Some(view) = list["panes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["label"] == "To-do")
    else {
        return Ok(());
    };
    let id = text(view, "pane_id");
    if valid_pane(id) && view["agent_status"] == "unknown" {
        let data = client.query(&["pane", "process-info", "--pane", id])?;
        if idle_shell(&data["process_info"], id) && coordinator::prompt_is_empty(client, id) {
            todo::restart(client, id)?;
        }
    }
    Ok(())
}
