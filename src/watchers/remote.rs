mod producer;

use crate::domain::remote::{
    DeviceId,
    agents::{AgentsSnapshot, unavailable},
    todo::{TodoSnapshot, unavailable as todo_unavailable},
};
use std::{
    collections::HashSet,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub(crate) const MAX_STREAMS: usize = 8;
pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(2);
const COLD_WAIT: Duration = Duration::from_secs(5);

#[cfg(test)]
pub(crate) type Source = Arc<dyn Fn(u64) -> Result<AgentsSnapshot, String> + Send + Sync>;
pub(crate) type MultiSource = Arc<dyn Fn(u64) -> Collected + Send + Sync>;
pub(crate) type Render = Arc<dyn Fn(&AgentsSnapshot) -> String + Send + Sync>;
pub(crate) type TodoRender = Arc<dyn Fn(&TodoSnapshot) -> String + Send + Sync>;
pub(crate) type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub(crate) struct Collected {
    pub(crate) agents: Result<AgentsSnapshot, String>,
    pub(crate) todo: Result<TodoSnapshot, String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Published {
    pub(crate) snapshot: AgentsSnapshot,
    pub(crate) fragment: String,
    pub(crate) todo: TodoSnapshot,
    pub(crate) todo_fragment: String,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) active: HashSet<DeviceId>,
    pub(super) refresh_requested: bool,
    pub(super) in_flight: bool,
    pub(super) last_published: Option<Instant>,
    pub(super) shutdown: bool,
    #[cfg(test)]
    pub(super) idle_waits: usize,
}

pub(super) struct Shared {
    pub(super) state: Mutex<State>,
    pub(super) wake: Condvar,
    #[cfg(test)]
    pub(super) test_wake: Condvar,
    pub(super) tx: watch::Sender<Arc<Published>>,
    pub(super) completed: watch::Sender<u64>,
    pub(super) lockout: watch::Sender<(u64, Option<Arc<[DeviceId]>>)>,
    pub(super) poll_interval: Duration,
}

#[derive(Clone)]
pub(crate) struct AgentsHub {
    shared: Arc<Shared>,
}

pub(crate) struct StreamLease {
    device: DeviceId,
    shared: Arc<Shared>,
    pub(crate) updates: watch::Receiver<Arc<Published>>,
    pub(crate) lockout: watch::Receiver<(u64, Option<Arc<[DeviceId]>>)>,
}

impl Drop for StreamLease {
    fn drop(&mut self) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.active.remove(&self.device);
            #[cfg(test)]
            self.shared.test_wake.notify_all();
        }
    }
}

impl AgentsHub {
    #[cfg(test)]
    pub(crate) fn start(
        source: Source,
        render: Render,
        poll_interval: Duration,
        clock: Clock,
    ) -> Self {
        let multi: MultiSource = Arc::new(move |now| Collected {
            agents: source(now),
            todo: Ok(crate::domain::remote::todo::empty(now)),
        });
        Self::start_all(
            multi,
            render,
            Arc::new(|_| String::new()),
            poll_interval,
            clock,
        )
    }

    pub(crate) fn start_all(
        source: MultiSource,
        render_agents: Render,
        render_todo: TodoRender,
        poll_interval: Duration,
        clock: Clock,
    ) -> Self {
        let initial = Arc::new(Published {
            snapshot: unavailable(0),
            fragment: String::new(),
            todo: todo_unavailable(0),
            todo_fragment: String::new(),
        });
        let (tx, _) = watch::channel(initial);
        let (completed, _) = watch::channel(0);
        let (lockout, _) = watch::channel((0, None));
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
            #[cfg(test)]
            test_wake: Condvar::new(),
            tx,
            completed,
            lockout,
            poll_interval,
        });
        let worker = shared.clone();
        let _ = thread::Builder::new()
            .name("remote-hub".into())
            .spawn(move || producer::run(&worker, &source, &render_agents, &render_todo, &clock));
        Self { shared }
    }

    pub(crate) fn subscribe(&self, device: DeviceId) -> Option<StreamLease> {
        let mut state = self.shared.state.lock().ok()?;
        if state.active.len() >= MAX_STREAMS || !state.active.insert(device) {
            return None;
        }
        self.shared.wake.notify_one();
        drop(state);
        Some(StreamLease {
            device,
            shared: self.shared.clone(),
            updates: self.shared.tx.subscribe(),
            lockout: self.shared.lockout.subscribe(),
        })
    }

    pub(crate) async fn latest(&self) -> Arc<Published> {
        let mut done = self.shared.completed.subscribe();
        if self.fresh_or_request() {
            return self.shared.tx.borrow().clone();
        }
        let _ = tokio::time::timeout(COLD_WAIT, done.changed()).await;
        self.shared.tx.borrow().clone()
    }

    pub(crate) fn on_lockout(&self) {
        self.shared
            .lockout
            .send_modify(|(n, _)| *n = n.wrapping_add(1));
    }

    pub(crate) fn set_paired(&self, paired: Vec<DeviceId>) {
        self.shared.lockout.send_if_modified(|(n, list)| {
            if list.as_deref() == Some(paired.as_slice()) {
                return false;
            }
            *list = Some(Arc::from(paired));
            *n = n.wrapping_add(1);
            true
        });
    }

    pub(crate) fn stop(&self) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.shutdown = true;
            self.shared.wake.notify_all();
        }
    }

    fn fresh_or_request(&self) -> bool {
        let Ok(mut state) = self.shared.state.lock() else {
            return false;
        };
        if state
            .last_published
            .is_some_and(|at| at.elapsed() < self.shared.poll_interval)
        {
            return true;
        }
        if !state.in_flight {
            state.refresh_requested = true;
            self.shared.wake.notify_one();
        }
        false
    }

    #[cfg(test)]
    pub(crate) fn wait_idle(&self, limit: Duration) -> bool {
        self.wait_state(limit, |s| s.idle_waits > 0)
    }

    #[cfg(test)]
    pub(crate) fn wait_active_streams(&self, expected: usize, limit: Duration) -> bool {
        self.wait_state(limit, |s| s.active.len() == expected)
    }

    #[cfg(test)]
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

#[cfg(test)]
mod tests;
