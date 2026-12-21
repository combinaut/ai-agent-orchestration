use crate::{domain::agents::initiative, external::watch::read, paths::Paths};
use Failure::{Refused, Usage};
use jiff::{Timestamp, tz::TimeZone};
use rustix::process::{Pid, test_kill_process};
use std::{fs, path::Path};

pub(crate) enum Failure {
    Usage(String),
    Refused(String),
}

fn start(path: &Path, name: &str) -> Option<Timestamp> {
    if path.extension()? != "json" || !path.is_file() {
        return None;
    }
    let row: serde_json::Value = serde_json::from_str(&read(path, 1024 * 1024).ok()?).ok()?;
    let pid = i32::try_from(row["pid"].as_u64()?)
        .ok()
        .filter(|p| *p > 0)?;
    if row["name"] != name || test_kill_process(Pid::from_raw(pid)?) == Err(rustix::io::Errno::SRCH)
    {
        return None;
    }
    Timestamp::from_millisecond(row["startedAt"].as_i64()?).ok()
}

fn session(name: &str) -> Option<Timestamp> {
    let paths = Paths::from_env().ok()?;
    fs::read_dir(paths.claude.sessions())
        .ok()?
        .flatten()
        .filter_map(|entry| start(&entry.path(), name))
        .max()
}

fn fresh(path: &Path, since: Timestamp) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| Timestamp::try_from(t).is_ok_and(|stamp| stamp > since))
}

pub(crate) fn check(path: &Path, name: &str) -> Result<String, Failure> {
    let handoff = std::path::absolute(path).map_err(|e| Usage(e.to_string()))?;
    let (file, id) = names(&handoff)?;
    let since =
        session(name).ok_or_else(|| Usage(format!("no live Claude session named {name}")))?;
    let page = format!("initiative_{id}.md");
    let path = handoff.with_file_name(&page);
    let label = path.display();
    let local = TimeZone::system().to_datetime(since);
    if !path.is_file() {
        return Err(Refused(format!("{label} is missing")));
    }
    if !fresh(&path, since) {
        return Err(Refused(format!(
            "{label} not touched since the session started at {local}"
        )));
    }
    let load = |p: &Path| {
        read(p, 4 * 1024 * 1024)
            .map_err(|e| Refused(format!("{label}: cannot read {}: {e}", p.display())))
    };
    let text = load(&handoff)?;
    if !fresh(&handoff, since) {
        return Err(Refused(format!(
            "{label}: {file} not rewritten since the session started"
        )));
    }
    if !initiative::filled(&text) {
        return Err(Refused(format!(
            "{label}: {file} lacks a filled 'Big picture changes since last handoff:' line"
        )));
    }
    initiative::validate(&load(&path)?, local).map_err(|s| Refused(format!("{label} {s}")))?;
    Ok(page)
}

fn names(handoff: &Path) -> Result<(&str, &str), Failure> {
    let file = handoff
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    let id = file
        .strip_prefix("handoff_")
        .and_then(|s| s.strip_suffix(".md"))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Usage("--handoff must be named handoff_<initiative>.md".into()))?;
    Ok((file, id))
}
