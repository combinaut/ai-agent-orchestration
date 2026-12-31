use super::*;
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
                todo: Arc::new(|_| String::new()),
                prs: Arc::new(|_| String::new()),
                machine: Arc::new(|_| String::new()),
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
