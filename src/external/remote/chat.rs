mod capture;
mod mailbox;
mod page;
mod reconnect;
pub(super) mod shown;
mod source;
mod succession;
#[cfg(test)]
mod tests;
mod watch;
use super::{auth::Auth, jobs::Jobs};
use crate::domain::{
    agents::Snapshot,
    remote::{
        DeviceId, Event,
        agents::AgentsSnapshot,
        chat::{self, ChatEarlier, ChatEvent, ChatPage, ChatSelection, Runtime},
    },
};
use axum::http::StatusCode as Code;
use source::Source;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tower_sessions::session::Id;

const ROLES: usize = 4;
const BUSY: Code = Code::TOO_MANY_REQUESTS;
const STALE: Code = Code::CONFLICT;
const DOWN: Code = Code::SERVICE_UNAVAILABLE;
type Result<T> = std::result::Result<T, Code>;

#[derive(Default, Clone)]
pub(super) struct Hub {
    inner: Arc<Mutex<State>>,
    history: Jobs,
    pub(super) routes: super::peers::Index,
}

#[derive(Default)]
struct State {
    previous: HashMap<DeviceId, reconnect::Last>,
    present: HashSet<String>,
    ambiguous: HashSet<u64>,
    omitted: bool,
    phones: HashMap<DeviceId, Phone>,
    sources: HashMap<String, Source>,
    refreshed: Option<Instant>,
    cache: HashMap<u64, capture::Cached>,
    ends: Vec<Event>,
    earlier: watch::HistoryRate,
    fetching: HashSet<(u64, String)>,
}

struct Phone {
    id: Id,
    lease: String,
    epoch: u32,
    target: Option<Target>,
    selected: Option<Instant>,
    reading: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct Target {
    selected: String,
    agent: String,
    role: u64,
    generation: u64,
    changed: bool,
}

impl Target {
    fn audit(&self, device: DeviceId, kind: chat::Action) -> Event {
        Event::Watch(device, self.role, self.generation, kind)
    }
}

impl Hub {
    fn lock(&self) -> Result<MutexGuard<'_, State>> {
        self.inner.lock().map_err(|_| DOWN)
    }

    pub(super) fn update(
        &self,
        paths: &crate::paths::Paths,
        raw: &Snapshot,
        snap: &AgentsSnapshot,
    ) {
        let ambiguous = chat::ambiguous(raw, snap);
        let home: Arc<str> = paths.claude.home().to_str().unwrap_or_default().into();
        let sources = chat::roster(raw, snap)
            .into_iter()
            .map(|(id, binding)| {
                let root = match binding.runtime {
                    Runtime::Claude => paths.claude.root().to_owned(),
                    Runtime::Agy => std::env::var_os("AGY_HOME").map_or_else(
                        || paths.claude.home().join(".gemini/antigravity-cli"),
                        std::path::PathBuf::from,
                    ),
                    Runtime::Codex => std::env::var_os("CODEX_HOME").map_or_else(
                        || paths.claude.home().join(".codex"),
                        std::path::PathBuf::from,
                    ),
                };
                let source = Source {
                    binding,
                    root,
                    home: Arc::clone(&home),
                };
                (id, source)
            })
            .collect();
        if let Ok(mut state) = self.lock() {
            state.ambiguous = ambiguous;
            state.observe(raw, snap);
            state.sources = sources;
            state.refreshed = Some(Instant::now());
            state.prune();
        }
    }

    pub(super) fn clear(&self) {
        if let Ok(mut state) = self.lock() {
            state.sources.clear();
            state.refreshed = None;
            state.prune();
        }
    }

    pub(super) fn connect(&self, device: DeviceId, id: Id) -> Result<String> {
        let lease = super::secret().map_err(|_| DOWN)?;
        let mut state = self.lock()?;
        if state.phones.len() >= 8 || state.phones.contains_key(&device) {
            return Err(BUSY);
        }
        state.phones.insert(
            device,
            Phone {
                id,
                lease: lease.clone(),
                epoch: 0,
                target: None,
                selected: None,
                reading: false,
            },
        );
        Ok(lease)
    }

    pub(super) fn disconnect(&self, device: DeviceId) {
        if let Ok(mut state) = self.lock() {
            state.depart(device);
            state.prune();
        }
    }
}

impl State {
    fn source(&self, id: &str) -> Result<&Source> {
        if self
            .refreshed
            .is_none_or(|at| at.elapsed() > Duration::from_secs(6))
        {
            return Err(DOWN);
        }
        self.sources.get(id).ok_or(STALE)
    }

    fn active(&self) -> HashSet<u64> {
        self.phones
            .values()
            .filter_map(|p| p.target.as_ref())
            .filter_map(|t| {
                let b = &self.source(&t.agent).ok()?.binding;
                (b.role == t.role && b.generation == t.generation).then_some(b.generation)
            })
            .collect()
    }

    fn prune(&mut self) {
        let active = self.active();
        self.cache.retain(|key, _| active.contains(key));
    }

    fn end(&mut self, device: DeviceId, t: &Target) {
        if self.ends.len() < 32 {
            self.ends.push(t.audit(device, chat::Action::End));
        }
    }

    fn phone(&mut self, device: DeviceId, id: Id, lease: &str) -> Result<&mut Phone> {
        self.phones
            .get_mut(&device)
            .filter(|p| p.id == id && p.lease == lease)
            .ok_or(STALE)
    }
}
