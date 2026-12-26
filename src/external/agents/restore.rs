use super::{Client, Herdr, Result, coordinator, todo};
use crate::{
    domain::agents::{coordinator::idle_shell, start::valid_pane, text},
    external::watch,
    paths::Paths,
};
use std::{
    env, fs,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) fn detach(session: &str) -> Result<()> {
    Command::new(env::current_exe()?)
        .args(["claude-resume", session])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

pub(crate) fn wake(session: &str) -> Result<()> {
    let paths = Paths::from_env().map_err(|e| super::Error::Message(e.to_string()))?;
    let dir = paths.orch.state("start");
    fs::create_dir_all(&dir)?;
    let guard = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("resume.lock"))?;
    if guard.try_lock().is_err() {
        return Ok(());
    }
    let deadline = Instant::now() + Duration::from_secs(300);
    let client = Client::new(&crate::external::settings::values()?, Some(deadline));
    let Ok(id) = env::var("HERDR_PANE_ID") else {
        return Ok(());
    };
    while Instant::now() < deadline {
        if !watch::native::ready(&paths, session) {
            return Ok(());
        }
        if ready(&client, &id, session) {
            return watch::native::resume(&paths, session)
                .map_err(|e| super::Error::Message(e.to_string()));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

fn ready(client: &Client, id: &str, session: &str) -> bool {
    let Ok(mut data) = client.query(&["agent", "list"]) else {
        return false;
    };
    let Some(rows) = data["agents"].as_array_mut() else {
        return false;
    };
    super::questions::overlay(rows);
    let Some(row) = rows.iter().find(|r| r["pane_id"] == id) else {
        return false;
    };
    row["agent_status"] == "idle"
        && row["agent"] == "claude"
        && row["tokens"]["role"] == "coordinator"
        && row["agent_session"]["value"] == session
        && super::composer_for(client, id).ok().flatten().as_deref() == Some("")
}

pub(super) fn restore_todo(client: &Client) -> Result<()> {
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
