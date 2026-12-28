use super::{Error, Path, Result, Value, atomic, json, lock, read};
use std::{
    io::{self, Write},
    time::Duration,
};

pub(crate) const MODES: [&str; 10] = [
    "context", "workers", "hog", "balance", "host", "prs", "audit", "pulls", "todo", "answers",
];
const MAX_INPUT: u64 = 8 * 1024 * 1024;

fn malformed() -> Error {
    Error::Invalid("invalid alert history or cursor".into())
}

fn append(row: &Value, gap: bool, out: &mut Vec<Value>) -> Result<()> {
    let mut alert: Value = serde_json::from_str(row["line"].as_str().ok_or_else(malformed)?)?;
    let events = alert
        .get_mut("events")
        .and_then(Value::as_array_mut)
        .ok_or_else(malformed)?;
    if gap {
        events.retain(|v| {
            matches!(
                v.as_str().and_then(|s| s.split_whitespace().next()),
                Some("MERGED" | "CLOSED")
            )
        });
        if events.is_empty() {
            return Ok(());
        }
    }
    if let Some(at) = row.get("at") {
        alert["at"] = at.clone();
    }
    out.push(alert);
    Ok(())
}

fn collect(name: &str, state: &Value, old: &mut Value, out: &mut Vec<Value>) -> Result<()> {
    let rows = state["events"].as_array().ok_or_else(malformed)?;
    let first = rows.first().and_then(|r| r["seq"].as_u64());
    if !state["reset"].is_null() && state["reset"] != old["reset"] {
        old["reset"] = state["reset"].clone();
        old["seq"] = 0.into();
        if let Some(line) = state["reset_line"].as_str()
            && first != Some(1)
        {
            out.push(json!({"mode":name,"events":[line]}));
        }
    }
    let mut seq = old["seq"].as_u64().unwrap_or_default();
    let gap = first.is_some_and(|n| n > seq.saturating_add(1));
    if gap {
        out.push(json!({"mode":name,"gap":true}));
    }
    for row in rows {
        let n = row["seq"].as_u64().ok_or_else(malformed)?;
        if n > seq {
            append(row, gap, out)?;
            seq = n;
        }
    }
    old["seq"] = seq.into();
    Ok(())
}

fn step(
    dir: &Path,
    name: &str,
    old: &mut Value,
    now: i64,
    limit: u64,
    out: &mut Vec<Value>,
) -> Result<()> {
    if old.is_null() {
        *old = json!({"since":now,"seq":0,"stale":false});
    }
    if !old.is_object() {
        return Err(malformed());
    }
    let grace = limit.max(super::health::grace(name));
    let data = history(&dir.join(format!("{name}.json")))?;
    let beat = dir.join(format!("{name}.heartbeat"));
    if let Some(value) = &data {
        collect(name, value, old, out)?;
    }
    let elapsed = now.saturating_sub(old["since"].as_i64().unwrap_or_default());
    let age = beat
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    let stale = elapsed > 0
        && elapsed.unsigned_abs() > grace
        && (data.is_none() || age.is_none_or(|d| d > Duration::from_secs(grace)));
    if old["stale"].as_bool().unwrap_or(false) != stale {
        let event = if stale {
            "HEARTBEAT STALE"
        } else {
            "HEARTBEAT RECOVERED"
        };
        out.push(json!({"mode":name,"events":[event]}));
        old["stale"] = stale.into();
    }
    Ok(())
}

pub(crate) fn run(dir: &Path, path: &Path, limit: u64, once: bool, modes: &[String]) -> Result<()> {
    let parent = validate_dir(dir, path)?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(malformed)?;
    if path.extension().is_some_and(|s| s == "lock") {
        return Err(malformed());
    }
    let _lease = lock(parent, stem)?;
    let mut cursor = if path.try_exists()? {
        serde_json::from_str(&read(path, MAX_INPUT)?)?
    } else {
        json!({})
    };
    if !cursor.is_object() {
        return Err(malformed());
    }
    loop {
        let before = cursor.clone();
        let out = poll(dir, modes, limit, &mut cursor)?;
        if !out.is_empty() {
            let mut stdout = io::stdout().lock();
            serde_json::to_writer(&mut stdout, &json!({"alerts":out}))?;
            stdout.write_all(b"\n")?;
            stdout.flush()?;
        }
        if cursor != before {
            atomic(path, &serde_json::to_vec(&cursor)?)?;
        }
        if once {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn poll(dir: &Path, modes: &[String], limit: u64, cursor: &mut Value) -> Result<Vec<Value>> {
    let now = jiff::Timestamp::now().as_second();
    let mut out = vec![];
    for name in MODES {
        if modes.is_empty() || modes.iter().any(|s| s == name) {
            step(dir, name, &mut cursor[name], now, limit, &mut out)?;
        }
    }
    Ok(out)
}

fn history(path: &Path) -> Result<Option<Value>> {
    match read(path, MAX_INPUT) {
        Ok(text) => Ok(serde_json::from_str(&text).ok()),
        Err(Error::Io(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn validate_dir<'a>(dir: &Path, path: &'a Path) -> Result<&'a Path> {
    if !dir.is_dir() {
        return Err(Error::Invalid(format!(
            "watcher state directory unavailable: {}",
            dir.display()
        )));
    }
    path.parent().ok_or_else(malformed)
}
