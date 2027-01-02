use super::{App, Duration, Paths, clock};
use crate::{
    domain::remote::{agents::AgentState, chat::Binding, message::Waiting},
    external::remote::{log::Log, peers},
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
                && wake(&app.auth.log, &paths, &row, now, &agent)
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
        if matches!(agent.state, AgentState::Working | AgentState::Waiting)
            || !row.due(now, &agent.session, idle)
        {
            return None;
        }
        Some(agent)
    }
}

fn wake(log: &Log, paths: &Paths, row: &Waiting, now: i64, agent: &Binding) -> bool {
    let Some(peer) = peers::route(paths, agent) else {
        return false;
    };
    if !log.claim(row, &agent.session, now).unwrap_or(false) {
        return false;
    }
    if peers::send(paths, &peer, &row.id) {
        let _ = log.woken(row, clock::seconds());
    }
    true
}

#[test]
fn mailbox_refresh_and_absence_clocks() {
    let mut inbox = Mailbox::default();
    let start = Instant::now();
    for seconds in 0..=120 {
        let now = start + Duration::from_secs(seconds);
        assert_eq!(inbox.refresh(now), seconds % 5 == 0);
        assert_eq!(inbox.ended(1, now), seconds >= 60);
    }
}

#[test]
fn mailbox_visits_settled_agents_after_a_turn_or_handover() {
    use crate::domain::remote::chat::Runtime;
    use crate::external::remote::{folder::Folder, log::MAX_PAGES};
    let home = tempfile::tempdir().unwrap();
    let log = Log::new(Folder::open(home.path().join("remote")).unwrap(), MAX_PAGES);
    let visit = |state, session: &str, wakes, now| {
        let agent = Binding {
            agent: "agent".into(),
            role: 1,
            generation: 1,
            session: session.into(),
            runtime: Runtime::Codex,
            state,
        };
        let row = waiting(wakes);
        Mailbox::default()
            .visit(&log, Some(agent), &row, now)
            .is_some()
    };
    for state in [AgentState::Idle, AgentState::Done] {
        assert!(!visit(state, "one", 1, 30));
        assert!(visit(state, "one", 1, 31));
        assert!(visit(state, "two", 1, 2));
    }
    for state in [AgentState::Working, AgentState::Waiting] {
        assert!(!visit(state, "one", 0, 1));
        assert!(!visit(state, "one", 1, 31));
        assert!(!visit(state, "two", 1, 2));
    }
}

#[cfg(test)]
fn waiting(wakes: u8) -> Waiting {
    Waiting {
        id: "message".into(),
        role: 1,
        session: Some("one".into()),
        wakes,
        round: 1,
        woken: 1,
    }
}

#[test]
fn signout_cleanup_periodic_mailbox_sweep_removes_orphans() {
    use crate::external::remote::{folder::Folder, log::MAX_PAGES};
    let home = tempfile::tempdir().unwrap();
    let log = Log::new(Folder::open(home.path().join("remote")).unwrap(), MAX_PAGES);
    let path = log
        .directory()
        .unwrap()
        .join("aa887766-1111-4000-8000-111111111111.part");
    std::fs::write(&path, b"partial").unwrap();
    Mailbox::default().sweep(&log, clock::seconds());
    assert!(!path.exists());
}
