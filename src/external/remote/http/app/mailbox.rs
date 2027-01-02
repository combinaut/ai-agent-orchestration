use super::{App, Duration, Paths, clock, io};
use crate::{
    domain::remote::{agents::AgentState, chat::Binding, message::Waiting},
    external::remote::log::Log,
};
use std::{collections::HashMap, time::Instant};

#[derive(Default)]
pub(super) struct Mailbox {
    swept: Option<Instant>,
    refreshed: Option<Instant>,
    gone: HashMap<u64, Instant>,
}

impl Mailbox {
    pub(super) fn tick(&mut self, app: &App) {
        let now = clock::seconds();
        let Ok(rows) = app.auth.log.waiting(now) else {
            return;
        };
        self.sweep(&app.auth.log, now);
        self.gone
            .retain(|role, _| rows.iter().any(|row| row.role == *role));
        if rows.is_empty() {
            return;
        }
        if self.refresh(Instant::now()) {
            app.agents.fresh_or_request();
        }
        let Ok(paths) = Paths::from_env() else { return };
        for row in rows {
            let Ok(holder) = app.chat.holder(row.role) else {
                continue;
            };
            if let Some(agent) = self.visit(&app.auth.log, holder, &row, now)
                && wake(app, &paths, &row, now, &agent)
            {
                break;
            }
        }
    }

    fn sweep(&mut self, log: &Log, now: i64) {
        if self
            .swept
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(600))
            && log.sweep(now, true).is_ok()
        {
            self.swept = Some(Instant::now());
        }
    }

    fn refresh(&mut self, now: Instant) -> bool {
        if self
            .refreshed
            .is_some_and(|t| now.duration_since(t) < Duration::from_secs(5))
        {
            return false;
        }
        self.refreshed = Some(now);
        true
    }

    fn ended(&mut self, role: u64, now: Instant) -> bool {
        let first = self.gone.entry(role).or_insert(now);
        now.duration_since(*first) >= Duration::from_secs(60)
    }

    fn visit(
        &mut self,
        log: &Log,
        holder: Option<Binding>,
        row: &Waiting,
        now: i64,
    ) -> Option<Binding> {
        let Some(agent) = holder else {
            if self.ended(row.role, Instant::now()) {
                let _ = log.ended(&row.id, now);
            }
            return None;
        };
        self.gone.remove(&row.role);
        let idle = matches!(agent.state, AgentState::Idle | AgentState::Done);
        if agent.state == AgentState::Waiting || !row.due(now, &agent.session, idle) {
            return None;
        }
        Some(agent)
    }
}

fn wake(app: &App, paths: &Paths, row: &Waiting, now: i64, agent: &Binding) -> bool {
    let log = &app.auth.log;
    let Ok(Some(peer)) = app.chat.routes.route(paths, agent) else {
        return false;
    };
    if !log.claim(row, &agent.session, now).unwrap_or(false) {
        return false;
    }
    if peer.send(paths, &row.id, row.wakes + 1) {
        let _ = log.woken(row, clock::seconds());
    }
    true
}

pub(super) fn started<T>(worker: io::Result<T>, mut faults: impl io::Write) -> Option<T> {
    if let Err(error) = &worker {
        let hint = "restart to deliver queued messages";
        let _ = writeln!(faults, "orch: cannot start mailbox ({error}), {hint}");
    }
    worker.ok()
}

#[test]
fn a_failed_mailbox_start_reports_the_cause_and_recovery() {
    let mut faults = Vec::new();
    let failure = io::Error::other("no threads");
    assert!(started::<()>(Err(failure), &mut faults).is_none());
    let text = String::from_utf8(faults).unwrap();
    assert!(text.contains("mailbox") && text.contains("no threads") && text.contains("restart"));
}

#[cfg(test)]
mod tests;
