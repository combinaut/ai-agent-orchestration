use super::{Error, Herdr, Result, Value};
use crate::domain::agents::close::{cell, safe};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

pub(super) fn capture(client: &impl Herdr, pane: &str, home: &Path) -> Result<Option<String>> {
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
pub(super) fn append(root: &Path, row: Option<&str>) -> Result<()> {
    let Some(row) = row else { return Ok(()) };
    fs::create_dir_all(root)?;
    let mut file = File::options()
        .create(true)
        .append(true)
        .open(root.join("usage-ledger.tsv"))?;
    super::lock::until(
        &file,
        Instant::now() + Duration::from_secs(1),
        Duration::from_millis(10),
        || false,
    )?;
    if file.metadata()?.len() == 0 {
        writeln!(
            file,
            "closed_at\towner\tworkspace_label\tagent_name\tpane\tsession_id\tmodel\tcost_usd"
        )?;
    }
    writeln!(file, "{row}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contention_has_a_deadline() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("usage-ledger.tsv");
        let owner = File::create(&path).unwrap();
        owner.lock().unwrap();
        let err = append(root.path(), Some("first")).unwrap_err();
        assert!(matches!(err,Error::Io(e) if e.kind()==std::io::ErrorKind::TimedOut));
        owner.unlock().unwrap();
        append(root.path(), Some("second")).unwrap();
        let data = fs::read_to_string(path).unwrap();
        assert_eq!(data.lines().count(), 2);
        assert!(data.ends_with("second\n"));
    }
}
