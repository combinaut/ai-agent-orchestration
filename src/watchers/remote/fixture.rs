use super::*;
use crate::domain::remote::agents::AgentsSnapshot;
impl AgentsHub {
    pub(crate) fn start(
        source: Source,
        render: Render,
        poll_interval: Duration,
        clock: Clock,
    ) -> Self {
        let multi: MultiSource = Box::new(move |now, _| Collected {
            agents: source(now),
            todo: Ok(crate::domain::remote::todo::empty(now)),
            prs: Some(Ok(crate::domain::remote::prs::empty(now))),
            machine: Some(Ok(crate::domain::remote::machine::empty(now))),
        });
        Self::start_all(
            multi,
            Renderers {
                agents: render,
                ..blank_renderers()
            },
            poll_interval,
            clock,
        )
    }

    pub(crate) fn wait_idle(&self, limit: Duration) -> bool {
        self.wait_state(limit, |s| s.idle_waits > 0)
    }

    pub(crate) fn wait_active_streams(&self, expected: usize, limit: Duration) -> bool {
        self.wait_state(limit, |s| s.active.len() == expected)
    }

    fn wait_state(&self, limit: Duration, ready: impl Fn(&State) -> bool) -> bool {
        let Ok(mut state) = self.shared.state.lock() else {
            return false;
        };
        let deadline = Instant::now() + limit;
        while !ready(&state) {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let Ok((next, _)) = self.shared.test_wake.wait_timeout(state, rem) else {
                return false;
            };
            state = next;
        }
        true
    }
}

#[test]
fn outage_starts_at_first_failed_poll_and_keeps_its_timestamp() {
    use crate::domain::remote::{agents::SourceStatus, todo::TodoStatus};
    use std::sync::atomic::{AtomicU64, Ordering};
    let clock = Arc::new(AtomicU64::new(100));
    let current = clock.clone();
    let hub = AgentsHub::start_all(
        Box::new(|_, _| Collected {
            agents: Err("down".into()),
            todo: Err("down".into()),
            prs: None,
            machine: None,
        }),
        blank_renderers(),
        Duration::ZERO,
        Arc::new(move || current.load(Ordering::SeqCst)),
    );
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    for now in [110, 120] {
        clock.store(now, Ordering::SeqCst);
        let value = rt.block_on(hub.latest());
        assert_eq!(
            value.snapshot.status,
            SourceStatus::Unavailable { since_utc: 110 }
        );
        assert_eq!(
            value.todo.status,
            TodoStatus::Unavailable { since_utc: 110 }
        );
    }
    hub.stop();
}

pub(super) fn blank_renderers() -> Renderers {
    Renderers {
        agents: Arc::new(|_| String::new()),
        todo: Arc::new(|_| String::new()),
        prs: Arc::new(|_| String::new()),
        machine: Arc::new(|_| String::new()),
    }
}

pub(super) fn live(now_utc: u64) -> AgentsSnapshot {
    AgentsSnapshot {
        rev: 0,
        captured_utc: now_utc,
        status: crate::domain::remote::agents::SourceStatus::Live,
        coordinator: None,
        groups: Vec::new(),
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    }
}
