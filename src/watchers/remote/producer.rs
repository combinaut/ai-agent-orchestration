use super::{
    Clock, MEDIUM_FACTOR, MultiSource, Published, Renderers, Shared,
    slot::{ScreenSlot, ScreenSnap},
};
use crate::domain::remote::{
    agents::{AgentsSnapshot, mark_stale, unavailable},
    machine::{
        MachineSnapshot, mark_stale as mark_machine_stale, unavailable as machine_unavailable,
    },
    prs::{PrsSnapshot, mark_stale as mark_prs_stale, unavailable as prs_unavailable},
    todo::{TodoSnapshot, mark_stale as mark_todo_stale, unavailable as todo_unavailable},
};
use std::{sync::Arc, time::Instant};

impl ScreenSnap for AgentsSnapshot {
    fn set_rev(&mut self, rev: u64) {
        self.rev = rev;
    }
    fn same_view(&self, other: &Self) -> bool {
        Self::same_view(self, other)
    }
    fn stale_from(&self, now: u64) -> Self {
        mark_stale(self, now)
    }
    fn unavailable_at(since: u64) -> Self {
        unavailable(since)
    }
}

impl ScreenSnap for TodoSnapshot {
    fn set_rev(&mut self, rev: u64) {
        self.rev = rev;
    }
    fn same_view(&self, other: &Self) -> bool {
        Self::same_view(self, other)
    }
    fn stale_from(&self, now: u64) -> Self {
        mark_todo_stale(self, now)
    }
    fn unavailable_at(since: u64) -> Self {
        todo_unavailable(since)
    }
}

impl ScreenSnap for PrsSnapshot {
    fn set_rev(&mut self, rev: u64) {
        self.rev = rev;
    }
    fn same_view(&self, other: &Self) -> bool {
        Self::same_view(self, other)
    }
    fn stale_from(&self, now: u64) -> Self {
        mark_prs_stale(self, now)
    }
    fn unavailable_at(since: u64) -> Self {
        prs_unavailable(since)
    }
}

impl ScreenSnap for MachineSnapshot {
    fn set_rev(&mut self, rev: u64) {
        self.rev = rev;
    }
    fn same_view(&self, other: &Self) -> bool {
        Self::same_view(self, other)
    }
    fn stale_from(&self, now: u64) -> Self {
        mark_machine_stale(self, now)
    }
    fn unavailable_at(since: u64) -> Self {
        machine_unavailable(since)
    }
}

struct Producer {
    agents: ScreenSlot<AgentsSnapshot>,
    todo: ScreenSlot<TodoSnapshot>,
    prs: ScreenSlot<PrsSnapshot>,
    machine: ScreenSlot<MachineSnapshot>,
    last_medium: Option<Instant>,
}

impl Producer {
    fn new() -> Self {
        Self {
            agents: ScreenSlot::new(),
            todo: ScreenSlot::new(),
            prs: ScreenSlot::new(),
            machine: ScreenSlot::new(),
            last_medium: None,
        }
    }

    fn step(&mut self, shared: &Shared, source: &MultiSource, renderers: &Renderers, now: u64) {
        let medium_interval = shared.poll_interval * MEDIUM_FACTOR;
        let include_medium = self
            .last_medium
            .is_none_or(|at| at.elapsed() >= medium_interval);
        if include_medium {
            self.last_medium = Some(Instant::now());
        }
        let collected = source(now, include_medium);
        let mut changed = self
            .agents
            .update(collected.agents, &*renderers.agents, now);
        changed |= self.todo.update(collected.todo, &*renderers.todo, now);
        if let Some(prs) = collected.prs {
            changed |= self.prs.update(prs, &*renderers.prs, now);
        }
        if let Some(machine) = collected.machine {
            changed |= self.machine.update(machine, &*renderers.machine, now);
        }
        if !changed {
            mark_published(shared);
            return;
        }
        let published = Arc::new(Published {
            snapshot: self.agents.snapshot(now),
            fragment: self.agents.html(),
            todo: self.todo.snapshot(now),
            todo_fragment: self.todo.html(),
            prs: self.prs.snapshot(now),
            prs_fragment: self.prs.html(),
            machine: self.machine.snapshot(now),
            machine_fragment: self.machine.html(),
        });
        shared.tx.send_replace(published);
        mark_published(shared);
    }
}

fn mark_published(shared: &Shared) {
    if let Ok(mut state) = shared.state.lock() {
        state.in_flight = false;
        state.last_published = Some(Instant::now());
    }
    shared.completed.send_modify(|n| *n = n.wrapping_add(1));
}

pub(super) fn run(shared: &Shared, source: &MultiSource, renderers: &Renderers, clock: &Clock) {
    let mut producer = Producer::new();
    while wait_for_work(shared) {
        producer.step(shared, source, renderers, clock());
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
