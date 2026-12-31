use super::{Clock, Published, Render, Shared, Source};
use crate::domain::remote::agents::{AgentsSnapshot, mark_stale, unavailable};
use std::{sync::Arc, time::Instant};

struct Producer {
    rev: u64,
    last: Option<AgentsSnapshot>,
    first_err: Option<u64>,
}

impl Producer {
    fn step(&mut self, shared: &Shared, source: &Source, render: &Render, now: u64) {
        let mut snap = match source(now) {
            Ok(snap) => {
                self.first_err = None;
                snap
            }
            Err(_) => self.failure_snapshot(now),
        };
        if self.last.as_ref().is_some_and(|p| p.same_view(&snap)) {
            mark_published(shared);
            return;
        }
        self.rev += 1;
        snap.rev = self.rev;
        let fragment = render(&snap);
        self.last = Some(snap.clone());
        let published = Arc::new(Published {
            snapshot: snap,
            fragment,
        });
        shared.tx.send_replace(published);
        mark_published(shared);
    }

    fn failure_snapshot(&mut self, now: u64) -> AgentsSnapshot {
        match &self.last {
            Some(prev) => mark_stale(prev, now),
            None => unavailable(*self.first_err.get_or_insert(now)),
        }
    }
}

fn mark_published(shared: &Shared) {
    if let Ok(mut state) = shared.state.lock() {
        state.in_flight = false;
        state.last_published = Some(Instant::now());
    }
    shared.completed.send_modify(|n| *n = n.wrapping_add(1));
}

pub(super) fn run(shared: &Shared, source: &Source, render: &Render, clock: &Clock) {
    let mut producer = Producer {
        rev: 0,
        last: None,
        first_err: None,
    };
    while wait_for_work(shared) {
        producer.step(shared, source, render, clock());
        pause_between_ticks(shared);
    }
}

fn wait_for_work(shared: &Shared) -> bool {
    let Ok(mut state) = shared.state.lock() else {
        return false;
    };
    while !state.shutdown && state.active.is_empty() && !state.refresh_requested {
        let Ok(next) = shared.wake.wait(state) else {
            return false;
        };
        state = next;
    }
    if state.shutdown {
        return false;
    }
    state.in_flight = true;
    state.refresh_requested = false;
    true
}

fn pause_between_ticks(shared: &Shared) {
    let Ok(state) = shared.state.lock() else {
        return;
    };
    if state.shutdown || state.active.is_empty() || state.refresh_requested {
        return;
    }
    let _ = shared.wake.wait_timeout(state, shared.poll_interval);
}
