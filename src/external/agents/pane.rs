use super::{Error, Exec, Herdr, Result, Value, Values, io, read};
use crate::domain::agents::{
    close::{cell, safe},
    start::valid_pane,
};
use std::{
    fs::{self, File},
    io::Write,
    os::unix::fs::FileTypeExt,
    path::{Path, PathBuf},
};

pub(crate) fn title(client: &impl Herdr, pane: &str, title: &str) -> Result<()> {
    if !valid_pane(pane) || title.is_empty() || title.contains(char::is_control) {
        return Err(Error::Usage("invalid pane or title"));
    }
    let data = client.query(&["pane", "process-info", "--pane", pane])?;
    let pid = data["process_info"]["shell_pid"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(Error::Invalid("missing shell pid"))?;
    let bytes = read(
        Exec::cmd("ps").args(["-p", &pid.to_string(), "-o", "tty="]),
        None,
    )?;
    let tty = String::from_utf8_lossy(&bytes);
    let tty = tty.trim().trim_start_matches("/dev/");
    let path = Path::new("/dev").join(tty);
    if !(tty.starts_with("tty") || tty.starts_with("pts/"))
        || tty.contains("..")
        || !path.metadata()?.file_type().is_char_device()
    {
        return Err(Error::Invalid("pane has no local terminal"));
    }
    write!(
        File::options().write(true).open(path)?,
        "\x1b]0;{title}\x07"
    )?;
    Ok(())
}

pub(super) fn folder(value: &str, default: PathBuf) -> PathBuf {
    if value.is_empty() {
        default
    } else {
        value.into()
    }
}

pub(crate) fn close(client: &impl Herdr, pane: &str, settings: &Values, home: &Path) -> Result<()> {
    if !valid_pane(pane) {
        return Err(Error::Usage("invalid pane id"));
    }
    let root = home.join(".claude/coordinator");
    let dir = folder(
        &settings["ORCH_CLOSED_DIR"],
        root.join("watchers/prod-context/closed"),
    );
    fs::create_dir_all(&dir)?;
    let marker = dir.join(pane);
    File::options()
        .append(true)
        .create(true)
        .open(&marker)?
        .set_modified(std::time::SystemTime::now())?;
    let row = ledger(client, pane, home);
    if let Err(e) = client.run(&["pane".into(), "close".into(), pane.into()]) {
        fs::remove_file(marker)?;
        return Err(e);
    }
    if let Err(e) = row.and_then(|r| append(&root, r.as_deref())) {
        let _ = writeln!(io::stderr(), "warning: usage ledger line not written: {e}");
    }
    Ok(())
}

fn ledger(client: &impl Herdr, pane: &str, home: &Path) -> Result<Option<String>> {
    let row = client.query(&["agent", "get", pane])?;
    let agent = &row["agent"];
    let Some(session) = agent["agent_session"]["value"].as_str().filter(|s| safe(s)) else {
        return Ok(None);
    };
    let id = agent["workspace_id"]
        .as_str()
        .ok_or(Error::Invalid("missing workspace"))?;
    let space = &client.query(&["workspace", "get", id])?["workspace"];
    let path = home
        .join(".claude/context-usage")
        .join(format!("{session}.usage"));
    let usage: Value = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let stamp = jiff::ZonedDateTime::now().strftime("%FT%T%:z").to_string();
    let row = [
        stamp,
        field(&space["tokens"]["owner"]),
        field(&space["label"]),
        field(&agent["name"]),
        pane.into(),
        session.into(),
        field(&usage["model"]),
        field(&usage["cost_usd"]),
    ];
    Ok(Some(
        row.iter().map(|s| cell(s)).collect::<Vec<_>>().join("\t"),
    ))
}
fn field(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}
fn append(root: &Path, row: Option<&str>) -> Result<()> {
    let Some(row) = row else { return Ok(()) };
    fs::create_dir_all(root)?;
    let mut file = File::options()
        .create(true)
        .append(true)
        .open(root.join("usage-ledger.tsv"))?;
    file.try_lock().map_err(io::Error::from)?;
    if file.metadata()?.len() == 0 {
        writeln!(
            file,
            "closed_at\towner\tworkspace_label\tagent_name\tpane\tsession_id\tmodel\tcost_usd"
        )?;
    }
    writeln!(file, "{row}")?;
    Ok(())
}
