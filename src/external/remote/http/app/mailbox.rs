use super::{App, Duration, Paths, clock};
use crate::{
    domain::remote::{agents::AgentState, message::Waiting},
    external::remote::peers,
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
        if self
            .swept
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(600))
            && app.auth.log.sweep(now, false).is_ok()
        {
            self.swept = Some(Instant::now());
        }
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
            if self.visit(app, &paths, &row, now) {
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

    fn visit(&mut self, app: &App, paths: &Paths, row: &Waiting, now: i64) -> bool {
        let Ok(holder) = app.chat.holder(row.role) else {
            return false;
        };
        let Some(agent) = holder else {
            if self.ended(row.role, Instant::now()) {
                let _ = app.auth.log.ended(&row.id, now);
            }
            return false;
        };
        self.gone.remove(&row.role);
        if !row.due(now, &agent.session, agent.state == AgentState::Idle) {
            return false;
        }
        let Some(peer) = peers::route(paths, &agent) else {
            return false;
        };
        if !app
            .auth
            .log
            .claim(row, &agent.session, now)
            .unwrap_or(false)
        {
            return false;
        }
        if peers::send(paths, &peer, &row.id) {
            let _ = app.auth.log.woken(row, clock::seconds());
        }
        true
    }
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
