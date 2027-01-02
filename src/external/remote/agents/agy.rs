mod files;
#[cfg(test)]
mod tests;

use super::{MAX_AGENTS, Session, missing_session, text};
use crate::domain::remote::agents::pane_id;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const PANES: usize = 4;
const REFRESH: Duration = Duration::from_secs(3);
const BUDGET: Duration = Duration::from_millis(600);

pub(in crate::external::remote) fn root(home: &Path) -> PathBuf {
    std::env::var_os("AGY_HOME").map_or_else(|| home.join(".gemini/antigravity-cli"), PathBuf::from)
}

#[derive(Default)]
pub(in crate::external::remote) struct Presence {
    recent: HashMap<String, Slot>,
    turn: u64,
    oldest_first: bool,
}

#[derive(Default)]
struct Slot {
    turn: u64,
    probe: Option<Probe>,
}

struct Probe {
    pid: u32,
    checked: Instant,
    session: Option<String>,
    retry: bool,
}

impl Presence {
    pub(super) fn enrich(
        &mut self,
        agents: &mut [Value],
        home: &Path,
        session: &Session,
        priority: &HashSet<String>,
    ) {
        let now = Instant::now();
        let end = now + BUDGET;
        let root = root(home);
        self.poll(
            agents,
            priority,
            now,
            |pane| session.process_info(pane, end).ok(),
            |pid| files::lookup(pid, &root, end),
        );
    }

    fn candidates<'a>(
        &mut self,
        agents: &'a mut [Value],
        priority: &HashSet<String>,
    ) -> Vec<(String, Slot, &'a mut Value)> {
        let mut previous = std::mem::take(&mut self.recent);
        let mut candidates: Vec<_> = agents
            .iter_mut()
            .take(MAX_AGENTS)
            .filter(|row| matches!(text(row, "agent"), "agy" | "gemini") && missing_session(row))
            .map(|row| {
                let pane = text(row, "pane_id").to_owned();
                let slot = previous.remove(&pane).unwrap_or_default();
                (pane, slot, row)
            })
            .collect();
        candidates.sort_by_key(|(_, slot, _)| slot.turn);
        prioritize(&mut candidates, priority, self.oldest_first);
        candidates
    }

    fn poll(
        &mut self,
        agents: &mut [Value],
        priority: &HashSet<String>,
        now: Instant,
        mut info: impl FnMut(&str) -> Option<Value>,
        mut lookup: impl FnMut(u32) -> Result<Option<String>, ()>,
    ) {
        let candidates = self.candidates(agents, priority);
        let mut exhausted = false;
        for (index, (pane, mut slot, row)) in candidates.into_iter().enumerate() {
            if index < PANES && Instant::now() < now + BUDGET {
                self.turn += 1;
                slot.turn = self.turn;
                slot.probe = check_pane(slot.probe.take(), &pane, info(&pane), now, &mut lookup);
            } else if index < PANES {
                exhausted = true;
            }
            if let Some(sid) = slot.probe.as_ref().and_then(|p| p.session.as_ref()) {
                row["agent_session"] = json!({"value":sid});
            }
            self.recent.insert(pane, slot);
        }
        self.oldest_first = exhausted && !self.oldest_first;
    }
}

fn prioritize(
    rows: &mut [(String, Slot, &mut Value)],
    priority: &HashSet<String>,
    oldest_first: bool,
) {
    let start = usize::from(oldest_first);
    let mut next = start;
    let limit = if rows.len() > PANES { PANES - 1 } else { PANES };
    for i in start..rows.len() {
        if next >= limit {
            break;
        }
        if priority.contains(&pane_id(rows[i].2)) {
            rows[next..=i].rotate_right(1);
            next += 1;
        }
    }
}

fn check_pane(
    last: Option<Probe>,
    pane: &str,
    info: Option<Value>,
    now: Instant,
    lookup: &mut impl FnMut(u32) -> Result<Option<String>, ()>,
) -> Option<Probe> {
    let Some(info) = info else {
        return retry(last);
    };
    refresh(last, foreground(&info, pane)?, now, lookup)
}

fn refresh(
    last: Option<Probe>,
    pid: u32,
    now: Instant,
    lookup: &mut impl FnMut(u32) -> Result<Option<String>, ()>,
) -> Option<Probe> {
    let last = last.filter(|p| p.pid == pid);
    if last
        .as_ref()
        .is_some_and(|p| !p.retry && now.duration_since(p.checked) < REFRESH)
    {
        return last;
    }
    if let Ok(session) = lookup(pid) {
        Some(Probe {
            pid,
            checked: now,
            session,
            retry: false,
        })
    } else {
        retry(last)
    }
}

fn retry(last: Option<Probe>) -> Option<Probe> {
    let mut probe = last.filter(|p| !p.retry)?;
    probe.retry = true;
    Some(probe)
}

fn foreground(info: &Value, pane: &str) -> Option<u32> {
    if pane.is_empty() || info["pane_id"] != pane {
        return None;
    }
    let mut processes = info["foreground_processes"]
        .as_array()?
        .iter()
        .filter(|p| p["name"] == "agy");
    let pid = u32::try_from(processes.next()?["pid"].as_u64()?).ok()?;
    (pid != 0 && processes.next().is_none()).then_some(pid)
}
