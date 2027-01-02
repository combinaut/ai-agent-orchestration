#[cfg(test)]
mod tests;
use super::succession::Move;
use super::{
    Arc, Auth, ChatEvent, ChatPage, DeviceId, Duration, Event, HashSet, Hub, Result, STALE, Source,
    State, Target, chat, page,
};
use crate::{external::remote::store::Store, paths::Paths};

pub(super) struct Cached {
    pub stamp: Option<page::Stamp>,
    page: ChatPage,
    can_send: Option<bool>,
}

impl Hub {
    pub(in crate::external::remote) async fn follow(&self, auth: Arc<Auth>, store: Store) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let Ok(work) = self.work() else { continue };
            if work.is_empty() {
                continue;
            }
            let (hub, auth, store) = (self.clone(), auth.clone(), store.clone());
            let _ = tokio::task::spawn_blocking(move || hub.tick(work, &auth, &store)).await;
        }
    }

    fn work(&self) -> Result<Work> {
        self.prepare(true)
    }
    fn logs(&self) -> Result<Vec<(Source, Option<page::Stamp>)>> {
        Ok(self.prepare(false)?.logs)
    }
    fn prepare(&self, drain: bool) -> Result<Work> {
        let mut state = self.lock()?;
        let mut work = Work {
            ends: if drain {
                std::mem::take(&mut state.ends)
            } else {
                vec![]
            },
            ..Work::default()
        };
        let mut seen = HashSet::new();
        for (&device, phone) in &state.phones {
            let Some(t) = &phone.target else { continue };
            if let Some(change) = state.movement(device) {
                work.changes.push(change);
                continue;
            }
            let Ok(source) = state.source(&t.agent) else {
                continue;
            };
            let b = &source.binding;
            if b.role != t.role || b.generation != t.generation {
                continue;
            }
            if seen.insert(b.generation) {
                work.logs.push((
                    source.clone(),
                    state.cache.get(&b.generation).and_then(|c| c.stamp),
                ));
            }
        }
        Ok(work)
    }

    fn store(
        &self,
        source: &Source,
        capture: Option<page::Capture>,
        can_send: Option<bool>,
    ) -> Result<()> {
        let mut state = self.lock()?;
        let b = &source.binding;
        if state.source(&b.agent)? != source || !state.active().contains(&b.generation) {
            return Err(STALE);
        }
        let mut next = capture.unwrap_or_else(|| {
            let mut page = source.empty("History unavailable");
            let mut row = chat::Record::new(0);
            row.gap("No verified conversation log");
            page.items = row.items;
            page::Capture { stamp: None, page }
        });
        if next.stamp.is_some()
            && let Some(old) = state.cache.get(&b.generation)
            && old.stamp == next.stamp
        {
            next.page = old.page.clone();
            next.page.status = b.status().into();
        }
        let page::Capture { stamp, page } = next;
        state.cache.insert(
            b.generation,
            Cached {
                stamp,
                page,
                can_send,
            },
        );
        Ok(())
    }

    pub(in crate::external::remote) fn event(&self, device: DeviceId) -> Option<ChatEvent> {
        let state = self.lock().ok()?;
        let phone = state.phones.get(&device)?;
        let t = phone.target.as_ref()?;
        let (row, page) = state.conversation(t);
        Some(ChatEvent {
            lease: phone.lease.clone(),
            epoch: phone.epoch,
            agent: t.selected.clone(),
            can_send: state.can_send(t),
            row,
            page,
        })
    }
}

impl State {
    pub(super) fn can_send(&self, t: &Target) -> Option<bool> {
        if self.ambiguous.contains(&t.role)
            || self.destination(t).ok()?.binding.generation != t.generation
        {
            return None;
        }
        self.cache.get(&t.generation)?.can_send
    }

    fn conversation(&self, t: &Target) -> (Option<String>, ChatPage) {
        let destination = self.destination(t);
        if let Ok(source) = destination
            && source.binding.generation == t.generation
            && let Some(capture) = self.cache.get(&t.generation)
        {
            let mut page = capture.page.clone();
            if t.changed {
                page::handover(&mut page);
            }
            return (Some(t.agent.clone()), page);
        }
        let (row, status) = if destination.err() == Some(STALE) {
            (None, "Agent is gone")
        } else {
            (Some(t.agent.clone()), "Waiting for verified history")
        };
        let page = ChatPage {
            generation: format!("{:x}", t.generation),
            items: vec![],
            before: None,
            status: status.into(),
        };
        (row, page)
    }
}

#[derive(Default)]
struct Work {
    ends: Vec<Event>,
    logs: Vec<(Source, Option<page::Stamp>)>,
    changes: Vec<Move>,
}

impl Work {
    fn is_empty(&self) -> bool {
        self.ends.is_empty() && self.logs.is_empty() && self.changes.is_empty()
    }
}

impl Hub {
    fn tick(&self, work: Work, auth: &Auth, store: &Store) {
        for event in work.ends {
            auth.note(event);
        }
        let moved = !work.changes.is_empty();
        for change in work.changes {
            let _ = change.apply(self, auth, store);
        }
        let logs = if moved {
            self.logs().unwrap_or_default()
        } else {
            work.logs
        };
        let paths = Paths::from_env().ok();
        for (source, stamp) in logs {
            self.refresh(paths.as_ref(), &source, stamp);
        }
    }

    fn refresh(&self, paths: Option<&Paths>, source: &Source, stamp: Option<page::Stamp>) {
        let capture = source.read(None, stamp);
        let can_send = paths
            .and_then(|p| self.routes.route(p, &source.binding).ok())
            .map(|r| r.is_some());
        let _ = self.store(source, capture, can_send);
    }
}
