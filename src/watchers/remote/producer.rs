use super::types::Medium;
use super::{Clock, Collected, MEDIUM_FACTOR, MultiSource, Published, Renderers, Shared};
use crate::domain::remote::{agents, machine, prs, todo};
use std::{sync::Arc, time::Instant};

fn step(shared: &Shared, collected: Collected, render: &Renderers, now: u64) {
    let mut view = shared.tx.borrow().clone();
    let read = collected.agents;
    let mut next = match read {
        Ok(value) => value,
        Err(_) if view.snapshot.rev == 0 => super::unavailable(now),
        Err(_) => agents::mark_stale(&view.snapshot, now),
    };
    if view.snapshot.rev == 0 || !view.snapshot.same_view(&next) {
        next.rev = view.snapshot.rev + 1;
        let view = Arc::make_mut(&mut view);
        view.fragment = (render.agents)(&next);
        view.snapshot = next;
    }
    let read = collected.todo;
    let mut next = match read {
        Ok(value) => value,
        Err(_) if view.todo.rev == 0 => super::todo_unavailable(now),
        Err(_) => todo::mark_stale(&view.todo, now),
    };
    if view.todo.rev == 0 || !view.todo.same_view(&next) {
        next.rev = view.todo.rev + 1;
        let view = Arc::make_mut(&mut view);
        view.todo_fragment = (render.todo)(&next);
        view.todo = next;
    }
    medium(&mut view, collected.prs, collected.machine, render, now);
    if !Arc::ptr_eq(&view, &shared.tx.borrow()) {
        shared.tx.send_replace(view);
    }
    mark_published(shared);
}
fn mark_published(shared: &Shared) {
    if let Ok(mut state) = shared.state.lock() {
        state.in_flight = false;
        state.last_published = Some(Instant::now());
    }
    shared.completed.send_modify(|n| *n = n.wrapping_add(1));
}

pub(super) fn run(shared: &Shared, source: &mut MultiSource, renderers: &Renderers, clock: &Clock) {
    let mut last: Option<Instant> = None;
    while wait_for_work(shared) {
        let medium = last.is_none_or(|at| at.elapsed() >= shared.poll_interval * MEDIUM_FACTOR);
        if medium {
            last = Some(Instant::now());
        }
        let now = clock();
        step(shared, source(now, medium), renderers, now);
        pause_between_ticks(shared);
    }
}

fn wait_for_work(shared: &Shared) -> bool {
    let Ok(mut state) = shared.state.lock() else {
        return false;
    };
    while !state.shutdown && state.active.is_empty() && !state.refresh_requested {
        #[cfg(test)]
        {
            state.idle_waits += 1;
            shared.test_wake.notify_all();
        }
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

fn medium(
    view: &mut Arc<Published>,
    prs: Medium<prs::PrsSnapshot>,
    machine: Medium<machine::MachineSnapshot>,
    render: &Renderers,
    now: u64,
) {
    if let Some(read) = prs {
        let mut next = read.unwrap_or_else(|failure| {
            let mut snap = prs::mark_stale(&view.prs, now);
            snap.failures = vec![failure];
            snap
        });
        if view.prs.rev == 0 || !view.prs.same_view(&next) {
            next.rev = view.prs.rev + 1;
            let view = Arc::make_mut(view);
            view.prs_fragment = (render.prs)(&next);
            view.prs = next;
        }
    }
    if let Some(read) = machine {
        let mut next = read.unwrap_or_else(|failure| {
            let mut snap = machine::mark_stale(&view.machine, now);
            snap.failures = vec![failure];
            snap
        });
        if view.machine.rev == 0 || !view.machine.same_view(&next) {
            next.rev = view.machine.rev + 1;
            let view = Arc::make_mut(view);
            view.machine_fragment = (render.machine)(&next);
            view.machine = next;
        }
    }
}
