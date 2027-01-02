use super::{App, Duration, Paths, clock};
use crate::{
    domain::remote::{agents::AgentState, chat::Binding, message::Waiting},
    external::remote::log::Log,
};
use std::{collections::HashMap, time::Instant};

#[derive(Default)]
pub(super) struct Mailbox {
    refreshed: Option<Instant>,
    gone: HashMap<u64, Instant>,
}

impl Mailbox {
    pub(super) fn tick(&mut self, app: &App) {
        let now = clock::seconds();
        let Ok(rows) = app.auth.log.waiting(now) else {
            return;
        };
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
    let Some(text) = crate::external::remote::peers::notice(&row.id, row.wakes + 1) else {
        return false;
    };
    if !log
        .claim_wake(row, &agent.session, now, &text)
        .unwrap_or(false)
    {
        return false;
    }
    if peer.deliver(paths, &text) {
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
fn mailbox_first_wake_and_retry_states() {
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
        assert_eq!(visit(state, "one", 0, 1), state == AgentState::Working);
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
fn mailbox_wakes_two_messages_once_in_order_during_one_turn() {
    use crate::domain::remote::{DeviceId, message::ChatSend};
    use crate::external::remote::{folder::Folder, log::MAX_PAGES};
    let home = tempfile::tempdir().unwrap();
    let log = Log::new(Folder::open(home.path().join("remote")).unwrap(), MAX_PAGES);
    let device = DeviceId::from_random([1; 16]);
    let ids = [2, 1].map(|n| format!("01234567-1234-4123-8123-{n:012}"));
    for id in &ids {
        let body = ChatSend {
            lease: String::new(),
            epoch: 1,
            id: id.clone(),
            text: id.clone(),
            again: false,
        };
        log.send(device, &body, 1, || Ok(1)).unwrap();
    }
    let mut wakes = Vec::new();
    for now in [1, 2, 400] {
        if let Some(row) = next_working(&log, now) {
            assert!(log.claim(&row, "one", now).unwrap());
            log.woken(&row, now).unwrap();
            wakes.push(row.id);
        }
    }
    assert_eq!(wakes, ids);
    for id in ids {
        assert_eq!(log.take(&id, Some("one"), 401).unwrap(), Some(id.clone()));
        assert_eq!(log.take(&id, Some("one"), 402).unwrap(), None);
    }
}

#[cfg(test)]
fn next_working(log: &Log, now: i64) -> Option<Waiting> {
    log.waiting(now).unwrap().into_iter().find(|row| {
        let agent = Binding {
            agent: "agent".into(),
            role: 1,
            generation: 1,
            session: "one".into(),
            runtime: crate::domain::remote::chat::Runtime::Claude,
            state: AgentState::Working,
        };
        Mailbox::default()
            .visit(log, Some(agent), row, now)
            .is_some()
    })
}
