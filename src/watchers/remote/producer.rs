use super::{
    AgentsSnapshot, Clock, Collected, MultiSource, Published, Render, Shared, TodoRender,
    TodoSnapshot,
};
use crate::domain::remote::{agents::mark_stale, todo::mark_stale as mark_todo_stale};
use std::{sync::Arc, time::Instant};

fn snapshots(collected: Collected, last: &Published, now: u64) -> (AgentsSnapshot, TodoSnapshot) {
    let snapshot = match collected.agents {
        Ok(value) => value,
        Err(_) if last.snapshot.rev == 0 => super::unavailable(now),
        Err(_) => mark_stale(&last.snapshot, now),
    };
    let todo = match collected.todo {
        Ok(value) => value,
        Err(_) if last.todo.rev == 0 => super::todo_unavailable(now),
        Err(_) => mark_todo_stale(&last.todo, now),
    };
    (snapshot, todo)
}

fn step(
    shared: &Shared,
    source: &mut MultiSource,
    render: &Render,
    todo_render: &TodoRender,
    now: u64,
) {
    let collected = source(now);
    let last = shared.tx.borrow().clone();
    let (mut snapshot, mut todo) = snapshots(collected, &last, now);
    let agents_changed = last.snapshot.rev == 0 || !snapshot.same_view(&last.snapshot);
    let todo_changed = last.todo.rev == 0 || !todo.same_view(&last.todo);
    if agents_changed || todo_changed {
        snapshot.rev = last.snapshot.rev + u64::from(agents_changed);
        todo.rev = last.todo.rev + u64::from(todo_changed);
        let fragment = if agents_changed {
            render(&snapshot)
        } else {
            snapshot = last.snapshot.clone();
            last.fragment.clone()
        };
        let todo_fragment = if todo_changed {
            todo_render(&todo)
        } else {
            todo = last.todo.clone();
            last.todo_fragment.clone()
        };
        shared.tx.send_replace(Arc::new(Published {
            snapshot,
            fragment,
            todo,
            todo_fragment,
        }));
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

pub(super) fn run(
    shared: &Shared,
    source: &mut MultiSource,
    render_agents: &Render,
    render_todo: &TodoRender,
    clock: &Clock,
) {
    while wait_for_work(shared) {
        step(shared, source, render_agents, render_todo, clock());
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
