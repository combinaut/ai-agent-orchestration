use super::{
    Alert, Mode, Result, State, Store, values,
    watch::{
        append,
        machine::{Process, output, process},
    },
};
use crate::domain::settings::Values;
use std::collections::{BTreeMap, BTreeSet};

type Rows<'a> = BTreeMap<&'a str, Process<'a>>;
pub(super) fn scan(db: &mut Store, old: &State, now: i64) -> Result<()> {
    let settings = values()?;
    let data = output(
        "ps",
        &["-Aww", "-o", "pid=,ppid=,rss=,etime=,lstart=,comm="],
    )?;
    let commands = output("ps", &["-Aww", "-o", "pid=,args="])?;
    let args = commands
        .lines()
        .filter_map(|l| l.trim().split_once(char::is_whitespace))
        .collect::<BTreeMap<_, _>>();
    let rows = data
        .lines()
        .filter_map(|l| process(l, &args))
        .map(|r| (r.pid, r))
        .collect::<Rows>();
    if rows.is_empty() {
        return Err(super::Error::Invalid("no process rows".into()));
    }
    let (mut state, mut alerts) = step(old, &rows, &settings);
    log_status(db, old, &mut state, &mut alerts, now);
    db.save(Mode::Hog, state, &alerts, now)
}
fn log(db: &Store, state: &State, now: i64) -> Result<()> {
    for line in state.active.values() {
        append(
            &db.dir.join("hog.log"),
            &format!(
                "{} {line}",
                jiff::Timestamp::from_second(now).unwrap_or_default()
            ),
        )?;
    }
    Ok(())
}
fn step(old: &State, rows: &Rows<'_>, settings: &Values) -> (State, Vec<Alert>) {
    let mut next = State {
        seq: old.seq,
        ..State::default()
    };
    let mut alerts = Vec::new();
    for row in rows.values() {
        let Some(kind) = hit(row, settings) else {
            continue;
        };
        let key = format!("{}:{}:{kind}", row.pid, row.start);
        let line = detail(kind, row, rows);
        let prior = old.active.get(&key);
        if let Some(previous) = prior.filter(|v| clear(v) != clear(&line)) {
            alerts.push(clear(previous));
        }
        if prior.is_none_or(|v| clear(v) != clear(&line)) {
            alerts.push(Alert::start(&line));
        }
        next.active.insert(key, line);
    }
    for (key, line) in &old.active {
        if next.active.contains_key(key) {
            continue;
        }
        let ended = clear(line);
        if !next.active.values().any(|v| clear(v) == ended) {
            alerts.push(ended);
        }
    }
    (next, alerts)
}
fn clear(line: &str) -> Alert {
    let prefix = line.split_once(" rss=").map_or(line, |(a, _)| a);
    let comm = line
        .split_once(" comm=")
        .and_then(|(_, s)| s.split_once(" cmd="))
        .map_or("", |(s, _)| s);
    Alert::clear(&format!("{prefix} comm={comm} cleared"))
}
fn hit(p: &Process<'_>, cfg: &Values) -> Option<&'static str> {
    let git = p.name == "git";
    let gb = p.rss / 1_048_576.;
    if git && gb >= cfg["ORCH_HOG_GIT_GB"].parse().ok()? {
        return Some("GITBIG");
    }
    if gb >= cfg["ORCH_HOG_GB"].parse().ok()? {
        return Some("HOG");
    }
    let daemon = p.command.contains(" fsmonitor--daemon run")
        || p.command.contains(" fsmonitor--daemon start");
    (git && !daemon && p.age >= cfg["ORCH_HOG_GIT_AGE_S"].parse().ok()?).then_some("GITLONG")
}
fn detail(kind: &str, p: &Process<'_>, rows: &Rows<'_>) -> String {
    let mut seen = BTreeSet::from([p.pid]);
    let mut parent = p.parent;
    let mut text = format!(
        "{kind} pid={} rss={:.1}GB age={}s comm=[{}] cmd=[{}] parents:",
        p.pid,
        p.rss / 1_048_576.,
        p.age,
        short(p.name, 60),
        short(p.name, 60)
    );
    for _ in 0..5 {
        if matches!(parent, "0" | "1") || !seen.insert(parent) {
            break;
        }
        let Some(row) = rows.get(parent) else {
            break;
        };
        text.push_str(" <- ");
        text.push_str(parent);
        text.push(' ');
        text.push_str(&short(row.name, 90));
        parent = row.parent;
    }
    text
}
fn short(s: &str, n: usize) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(n)
        .collect()
}

fn log_status(db: &Store, old: &State, state: &mut State, alerts: &mut Vec<Alert>, now: i64) {
    let was = old.since.contains_key("log_failed");
    let failed = if state.active.is_empty() {
        was
    } else {
        log(db, state, now).is_err()
    };
    if failed {
        state.since.insert("log_failed".into(), now);
    }
    if failed != was {
        alerts.push(if failed {
            Alert::start("hog LOG WRITE FAILED")
        } else {
            Alert::clear("hog LOG WRITE RECOVERED")
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threshold_and_clear() {
        let data = "12 1 2097152 03:00 Sun Dec 20 00:00:00 2026 git";
        let rows = Rows::from([("12", process(data, &BTreeMap::new()).unwrap())]);
        let cfg = Values::from([("ORCH_HOG_GIT_GB", "2".into())]);
        let (state, events) = step(&State::default(), &rows, &cfg);
        assert!(
            state
                .active
                .contains_key("12:Sun Dec 20 00:00:00 2026:GITBIG")
        );
        assert!(events[0].text.starts_with("GITBIG pid=12 rss=2.0GB"));
        assert_eq!(step(&state, &rows, &cfg).1, Vec::new());
        assert_eq!(
            step(&state, &Rows::new(), &cfg).1[0].text,
            "GITBIG pid=12 comm=[git] cleared"
        );
    }
}

#[test]
fn records_exclude_child_and_parent_arguments() {
    let args = BTreeMap::from([("12", "git child-secret"), ("11", "sh parent-secret")]);
    let rows = Rows::from([
        (
            "12",
            process("12 11 2097152 03:00 Sun Dec 20 00:00:00 2026 git", &args).unwrap(),
        ),
        (
            "11",
            process("11 1 1 03:00 Sun Dec 20 00:00:00 2026 sh", &args).unwrap(),
        ),
    ]);
    let text = detail("HOG", &rows["12"], &rows);
    assert!(!text.contains("secret"), "{text}");
    assert!(text.contains("git") && text.contains("sh"));
}
