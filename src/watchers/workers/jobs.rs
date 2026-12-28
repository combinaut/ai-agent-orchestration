use super::{Alert, Result, Snapshot, State, watch};
use regex::Regex;
use std::time::{Duration, Instant};
pub(super) fn filter(
    s: &Snapshot,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
) -> Result<()> {
    let pattern=Regex::new(r"(?m)^\s*[1-9]\d* (?:monitors?|shells?) still running(?:\s.*)?$|[·,] [1-9]\d* (?:monitors?|shells?)(?:\s|,|$)|^\s*(?:[•*] Working[^\n]* · )?[1-9]\d* background terminals? running · /ps to view · /stop to close\s*$").map_err(|e|crate::watchers::Error::Invalid(e.to_string()))?;
    let end = Instant::now() + Duration::from_secs(10);
    let client = crate::external::agents::Client::new(&s.cfg, Some(end));
    remember(s, old, next);
    alerts.retain(|a| {
        if !a.text.starts_with("WORKER WAITING ") || a.reason != "start" || Instant::now() >= end {
            return true;
        }
        let Some((key, _)) = next
            .active
            .iter()
            .find(|(k, v)| k.starts_with("wait:") && **v == a.text)
        else {
            return true;
        };
        let key = key.clone();
        let Some(pane) = a
            .text
            .rsplit_once(" pane=")
            .and_then(|(_, s)| s.split_whitespace().next())
        else {
            return true;
        };
        if s.signals.asking.contains(pane) || !busy(&client.bin, pane, end, &pattern, next) {
            return true;
        }
        restore(&key, old, next);
        false
    });
    Ok(())
}
fn restore(key: &str, old: &State, next: &mut State) {
    next.active.remove(key);
    if let Some(value) = old.active.get(key) {
        next.active.insert(key.into(), value.clone());
    }
    let sent = format!("sent:{key}");
    next.since.remove(&sent);
    if let Some(at) = old.since.get(&sent) {
        next.since.insert(sent, *at);
    }
}
fn busy(bin: &str, pane: &str, end: Instant, pattern: &Regex, next: &mut State) -> bool {
    let args = [
        "pane",
        "read",
        pane,
        "--source",
        "recent-unwrapped",
        "--lines",
        "16",
    ];
    let limit = end
        .saturating_duration_since(Instant::now())
        .min(Duration::from_secs(5));
    let key = format!("read:{pane}");
    match watch::machine::timed(bin, &args, limit) {
        Ok(s) => {
            next.active.remove(&key);
            pattern.is_match(&s)
        }
        Err(e) => {
            if next.active.insert(key, String::new()).is_none() {
                eprintln!(
                    "workers: pane {pane} background-job read failed ({e}); treating as not busy"
                );
            }
            false
        }
    }
}
fn remember(s: &Snapshot, old: &State, next: &mut State) {
    for r in &s.roster.rows {
        let key = format!("read:{}", r.pane);
        if old.active.contains_key(&key) {
            next.active.insert(key, String::new());
        }
    }
}
