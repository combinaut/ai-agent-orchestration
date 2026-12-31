use super::{Clock, MultiSource, Published, Render, Shared, TodoRender};
use crate::domain::remote::{
    agents::{AgentsSnapshot, mark_stale, unavailable},
    todo::{TodoSnapshot, mark_stale as mark_todo_stale, unavailable as todo_unavailable},
};
use std::{sync::Arc, time::Instant};

struct Producer {
    agents_rev: u64,
    last_agents: Option<AgentsSnapshot>,
    first_agents_err: Option<u64>,
    agents_html: String,
    todo_rev: u64,
    last_todo: Option<TodoSnapshot>,
    first_todo_err: Option<u64>,
    todo_html: String,
}

impl Producer {
    fn new() -> Self {
        Self {
            agents_rev: 0,
            last_agents: None,
            first_agents_err: None,
            agents_html: String::new(),
            todo_rev: 0,
            last_todo: None,
            first_todo_err: None,
            todo_html: String::new(),
        }
    }

    fn step(
        &mut self,
        shared: &Shared,
        source: &MultiSource,
        render_agents: &Render,
        render_todo: &TodoRender,
        now: u64,
    ) {
        let collected = source(now);
        let agents_changed = self.update_agents(collected.agents, render_agents, now);
        let todo_changed = self.update_todo(collected.todo, render_todo, now);
        if !agents_changed && !todo_changed {
            mark_published(shared);
            return;
        }
        let published = Arc::new(Published {
            snapshot: self.last_agents.clone().unwrap_or_else(|| unavailable(now)),
            fragment: self.agents_html.clone(),
            todo: self
                .last_todo
                .clone()
                .unwrap_or_else(|| todo_unavailable(now)),
            todo_fragment: self.todo_html.clone(),
        });
        shared.tx.send_replace(published);
        mark_published(shared);
    }

    fn update_agents(
        &mut self,
        read: Result<AgentsSnapshot, String>,
        render: &Render,
        now: u64,
    ) -> bool {
        let mut snap = match read {
            Ok(snap) => {
                self.first_agents_err = None;
                snap
            }
            Err(_) => match &self.last_agents {
                Some(prev) => mark_stale(prev, now),
                None => unavailable(*self.first_agents_err.get_or_insert(now)),
            },
        };
        if self
            .last_agents
            .as_ref()
            .is_some_and(|p| p.same_view(&snap))
        {
            return false;
        }
        self.agents_rev += 1;
        snap.rev = self.agents_rev;
        self.agents_html = render(&snap);
        self.last_agents = Some(snap);
        true
    }

    fn update_todo(
        &mut self,
        read: Result<TodoSnapshot, String>,
        render: &TodoRender,
        now: u64,
    ) -> bool {
        let mut snap = match read {
            Ok(snap) => {
                self.first_todo_err = None;
                snap
            }
            Err(_) => match &self.last_todo {
                Some(prev) => mark_todo_stale(prev, now),
                None => todo_unavailable(*self.first_todo_err.get_or_insert(now)),
            },
        };
        if self.last_todo.as_ref().is_some_and(|p| p.same_view(&snap)) {
            return false;
        }
        self.todo_rev += 1;
        snap.rev = self.todo_rev;
        self.todo_html = render(&snap);
        self.last_todo = Some(snap);
        true
    }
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
    source: &MultiSource,
    render_agents: &Render,
    render_todo: &TodoRender,
    clock: &Clock,
) {
    let mut producer = Producer::new();
    while wait_for_work(shared) {
        producer.step(shared, source, render_agents, render_todo, clock());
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
