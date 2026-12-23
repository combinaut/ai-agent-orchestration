use super::{Agent, Alert, Snapshot, State, watch};
use crate::external::agents::Client;
use std::time::{Duration, Instant};

const MAX_READS: usize = 32;

pub(super) fn scan(
    snap: &Snapshot,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
) {
    let client = Client::new(&snap.cfg, None);
    let deadline = Instant::now() + Duration::from_secs(8);
    observe(&snap.roster.rows, old, next, alerts, now, |pane| {
        let remaining = deadline.checked_duration_since(Instant::now())?;
        let args = [
            "pane", "read", pane, "--source", "visible", "--format", "text",
        ];
        Some(watch::machine::timed(
            &client.bin,
            &args,
            remaining.min(Duration::from_secs(1)),
        ))
    });
}

fn observe(
    rows: &[Agent],
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
    mut screen: impl FnMut(&str) -> Option<super::Result<String>>,
) {
    let mut workers: Vec<_> = rows.iter().filter(|row| eligible(row)).collect();
    workers.sort_by_key(|row| old.since.get(&key(row)).copied().unwrap_or(i64::MIN));
    for (index, row) in workers.into_iter().enumerate() {
        let frame = (index < MAX_READS).then(|| screen(&row.pane)).flatten();
        inspect(row, old, next, alerts, now, frame);
    }
}

fn inspect(
    row: &Agent,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
    frame: Option<super::Result<String>>,
) {
    let key = key(row);
    if let Some(last) = frame
        .as_ref()
        .map(|_| now)
        .or_else(|| old.since.get(&key).copied())
    {
        next.since.insert(key.clone(), last);
    }
    let prior = old.active.get(&key);
    match frame.and_then(Result::ok) {
        Some(text) if blocked(&row.provider, &text) => {
            let line = format!("WORKER BLOCKED {} first-run", row.pane);
            if prior != Some(&line) {
                let mut alert = Alert::start(&line);
                alert.owner.clone_from(&row.owner);
                alerts.push(alert);
            }
            next.active.insert(key, line);
        }
        None if let Some(line) = prior => {
            next.active.insert(key, line.clone());
        }
        _ => (),
    }
}

fn eligible(row: &Agent) -> bool {
    !row.leader()
        && row.owner.is_some()
        && matches!(row.provider.as_str(), "codex" | "agy" | "gemini")
}

fn key(row: &Agent) -> String {
    format!(
        "first-run:{}:{}",
        row.key(),
        row.owner.as_deref().unwrap_or_default()
    )
}

fn blocked(provider: &str, frame: &str) -> bool {
    frame.lines().any(|line| {
        let heading = line.trim_start_matches(|c: char| c.is_whitespace() || "│┃║".contains(c));
        heading.starts_with("Trust this folder?")
            || match provider {
                "codex" => heading.starts_with("Do you trust the contents of this directory?"),
                "agy" | "gemini" => heading.starts_with("Terms of Service & Data Use"),
                _ => false,
            }
    })
}

#[cfg(test)]
mod tests {
    use super::{Agent, MAX_READS, State, observe};

    #[test]
    fn deferred_workers_get_the_next_scan() {
        let rows: Vec<_> = (0..MAX_READS * 2)
            .map(|i| Agent {
                pane: format!("p{i}"),
                owner: Some("architect".into()),
                provider: "codex".into(),
                ..Agent::default()
            })
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut read = |pane: &str| {
            assert!(seen.insert(pane.to_owned()));
            Some(Ok(String::new()))
        };
        let mut state = State::default();
        observe(
            &rows,
            &State::default(),
            &mut state,
            &mut vec![],
            1,
            &mut read,
        );
        assert_eq!(state.since.len(), MAX_READS);
        observe(&rows, &state, &mut State::default(), &mut vec![], 2, read);
        assert_eq!(seen.len(), rows.len());
    }
}
