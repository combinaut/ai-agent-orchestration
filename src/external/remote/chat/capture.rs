#[cfg(test)]
mod tests;
use super::{
    Arc, Auth, ChatEvent, ChatPage, DeviceId, Duration, Event, HashSet, Hub, Result, STALE, Source,
    State, Target, chat, page,
};
use chat::Action;

impl Hub {
    pub(in crate::external::remote) async fn follow(&self, auth: Arc<Auth>) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let Ok(work) = self.work() else { continue };
            if work.is_empty() {
                continue;
            }
            let (hub, auth) = (self.clone(), auth.clone());
            let _ = tokio::task::spawn_blocking(move || hub.tick(work, &auth)).await;
        }
    }

    fn work(&self) -> Result<Work> {
        let mut state = self.lock()?;
        let mut work = Work {
            ends: std::mem::take(&mut state.ends),
            ..Work::default()
        };
        let mut seen = HashSet::new();
        for (&device, phone) in &state.phones {
            let Some(t) = &phone.target else { continue };
            let Ok(source) = state.source(&t.agent) else {
                continue;
            };
            let b = &source.binding;
            if b.role != t.role {
                continue;
            }
            if b.generation != t.generation {
                work.changes.push((device, t.clone()));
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

    fn store(&self, source: &Source, capture: Option<page::Capture>) -> Result<()> {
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
        state.cache.insert(b.generation, next);
        Ok(())
    }

    fn handover(&self, auth: &Auth, device: DeviceId, old: &Target) -> Result<()> {
        let mut next = old.clone();
        let source = self.lock()?.source(&old.agent)?.clone();
        if source.binding.role != old.role {
            return Err(STALE);
        }
        next.generation = source.binding.generation;
        next.changed = true;
        auth.write(next.audit(device, Action::Handover))?;
        let mut state = self.lock()?;
        if state.source(&old.agent)? != &source {
            return Err(STALE);
        }
        let phone = state.phones.get_mut(&device).ok_or(STALE)?;
        if phone.target.as_ref() != Some(old) {
            return Err(STALE);
        }
        phone.target = Some(next);
        Ok(())
    }

    pub(in crate::external::remote) fn event(&self, device: DeviceId) -> Option<ChatEvent> {
        let state = self.lock().ok()?;
        let phone = state.phones.get(&device)?;
        let t = phone.target.as_ref()?;
        let mut page = state.visible(t).unwrap_or_else(|| ChatPage {
            generation: format!("{:x}", t.generation),
            items: vec![],
            before: None,
            status: "Waiting for verified history".into(),
        });
        if t.changed {
            page::handover(&mut page);
        }
        Some(ChatEvent {
            lease: phone.lease.clone(),
            epoch: phone.epoch,
            agent: t.agent.clone(),
            page,
        })
    }
}

impl State {
    fn visible(&self, t: &Target) -> Option<ChatPage> {
        let b = &self.source(&t.agent).ok()?.binding;
        if b.role != t.role || b.generation != t.generation {
            return None;
        }
        Some(self.cache.get(&b.generation)?.page.clone())
    }
}

#[derive(Default)]
struct Work {
    ends: Vec<Event>,
    logs: Vec<(Source, Option<page::Stamp>)>,
    changes: Vec<(DeviceId, Target)>,
}

impl Work {
    fn is_empty(&self) -> bool {
        self.ends.is_empty() && self.logs.is_empty()
    }
}

impl Hub {
    fn tick(&self, work: Work, auth: &Auth) {
        for event in work.ends {
            auth.note(event);
        }
        for (source, stamp) in work.logs {
            let capture = source.read(None, stamp);
            let _ = self.store(&source, capture);
        }
        for (device, target) in work.changes {
            let _ = self.handover(auth, device, &target);
        }
    }
}
