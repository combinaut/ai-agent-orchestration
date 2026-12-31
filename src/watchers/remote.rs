mod producer;

use crate::domain::remote::{
    DeviceId,
    agents::{AgentsSnapshot, unavailable},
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

pub(crate) type Source = Arc<dyn Fn(u64) -> Result<AgentsSnapshot, String> + Send + Sync>;
pub(crate) type Render = Arc<dyn Fn(&AgentsSnapshot) -> String + Send + Sync>;
pub(crate) type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

#[derive(Clone, Debug)]
pub(crate) struct Published {
    pub(crate) snapshot: AgentsSnapshot,
    pub(crate) fragment: String,
}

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
    pub(super) lockout: watch::Sender<u64>,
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
    pub(crate) lockout: watch::Receiver<u64>,
}

impl Drop for StreamLease {
    fn drop(&mut self) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.active.remove(&self.device);
        }
    }
}

impl AgentsHub {
    pub(crate) fn start(
        source: Source,
        render: Render,
        poll_interval: Duration,
        clock: Clock,
    ) -> Self {
        let initial = Arc::new(Published {
            snapshot: unavailable(0),
            fragment: String::new(),
        });
        let (tx, _) = watch::channel(initial);
        let (lockout, _) = watch::channel(0);
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
            tx,
            lockout,
            poll_interval,
        });
        let worker = shared.clone();
        let _ = thread::Builder::new()
            .name("remote-agents".into())
            .spawn(move || producer::run(&worker, &source, &render, &clock));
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
        if self.is_fresh() {
            return self.shared.tx.borrow().clone();
        }
        let mut rx = self.shared.tx.subscribe();
        self.request_refresh();
        let _ = tokio::time::timeout(COLD_WAIT, rx.changed()).await;
        rx.borrow().clone()
    }

    pub(crate) fn on_lockout(&self) {
        self.shared.lockout.send_modify(|n| *n = n.wrapping_add(1));
    }

    pub(crate) fn stop(&self) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.shutdown = true;
            self.shared.wake.notify_all();
        }
    }

    fn is_fresh(&self) -> bool {
        let Ok(state) = self.shared.state.lock() else {
            return false;
        };
        state
            .last_published
            .is_some_and(|at| at.elapsed() < self.shared.poll_interval)
    }

    fn request_refresh(&self) {
        if let Ok(mut state) = self.shared.state.lock()
            && !state.in_flight
        {
            state.refresh_requested = true;
            self.shared.wake.notify_one();
        }
    }
}

#[cfg(test)]
mod tests;
