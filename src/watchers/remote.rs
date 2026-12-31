mod producer;
mod slot;
mod types;

use crate::domain::remote::{
    DeviceId, agents::unavailable, machine::unavailable as machine_unavailable,
    prs::unavailable as prs_unavailable, todo::unavailable as todo_unavailable,
};
use std::{
    collections::HashSet,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::watch;
pub(crate) use types::{Clock, Collected, MultiSource, Published, Renderers};
#[cfg(test)]
pub(crate) use types::{Render, Source};

pub(crate) const MAX_STREAMS: usize = 8;
pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(2);
pub(crate) const MEDIUM_FACTOR: u32 = 5;
const COLD_WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct State {
    pub(super) active: HashSet<DeviceId>,
    pub(super) refresh_requested: bool,
    pub(super) in_flight: bool,
    pub(super) last_published: Option<Instant>,
    pub(super) shutdown: bool,
}

pub(super) struct Shared {
    pub(super) state: Mutex<State>,
    pub(super) wake: Condvar,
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
        let multi: MultiSource = Arc::new(move |now, include_medium| Collected {
            agents: source(now),
            todo: Ok(crate::domain::remote::todo::empty(now)),
            prs: include_medium.then(|| Ok(crate::domain::remote::prs::empty(now))),
            machine: include_medium.then(|| Ok(crate::domain::remote::machine::empty(now))),
        });
        let renderers = Renderers {
            agents: render,
            todo: Arc::new(|_| String::new()),
            prs: Arc::new(|_| String::new()),
            machine: Arc::new(|_| String::new()),
        };
        Self::start_all(multi, renderers, poll_interval, clock)
    }

    pub(crate) fn start_all(
        source: MultiSource,
        renderers: Renderers,
        poll_interval: Duration,
        clock: Clock,
    ) -> Self {
        let initial = Arc::new(Published {
            snapshot: unavailable(0),
            fragment: String::new(),
            todo: todo_unavailable(0),
            todo_fragment: String::new(),
            prs: prs_unavailable(0),
            prs_fragment: String::new(),
            machine: machine_unavailable(0),
            machine_fragment: String::new(),
        });
        let (tx, _) = watch::channel(initial);
        let (completed, _) = watch::channel(0);
        let (lockout, _) = watch::channel((0, None));
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
            tx,
            completed,
            lockout,
            poll_interval,
        });
        let worker = shared.clone();
        let _ = thread::Builder::new()
            .name("remote-hub".into())
            .spawn(move || producer::run(&worker, &source, &renderers, &clock));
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
}

#[cfg(test)]
mod cadence_tests;
#[cfg(test)]
mod tests;
