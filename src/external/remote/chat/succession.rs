use super::{Auth, DOWN, DeviceId, Hub, Id, Result, STALE, Source, State, Target, chat::Action};
use crate::external::remote::{clock, store::Store};

pub(super) struct Move {
    device: DeviceId,
    id: Id,
    lease: String,
    epoch: u32,
    old: Target,
    next: Target,
}

impl State {
    pub(super) fn observe(&mut self, raw: &super::Snapshot, snap: &super::AgentsSnapshot) {
        self.omitted = snap.omitted > 0;
        let current = self
            .phones
            .values()
            .filter_map(|p| p.target.as_ref())
            .chain(self.previous.values().map(|v| &v.target));
        let ids: std::collections::HashSet<_> = current.map(|t| &t.agent).collect();
        self.present.clear();
        if ids.is_empty() {
            return;
        }
        self.present = raw
            .agents
            .iter()
            .chain(&raw.panes)
            .map(crate::domain::remote::agents::pane_id)
            .filter(|id| ids.contains(id))
            .collect();
    }

    pub(super) fn destination(&self, t: &Target) -> Result<&Source> {
        if self.refreshed.is_none() {
            return Err(DOWN);
        }
        if self.sources.contains_key(&t.agent) || self.present.contains(&t.agent) {
            let current = self.source(&t.agent)?;
            return (current.binding.role == t.role)
                .then_some(current)
                .ok_or(STALE);
        }
        if self.omitted || self.ambiguous.contains(&t.role) {
            return Err(STALE);
        }
        let mut candidates = self.sources.values().filter(|s| s.binding.role == t.role);
        let one = candidates.next().ok_or(STALE)?;
        if candidates.next().is_some() {
            return Err(STALE);
        }
        self.source(&one.binding.agent)
    }

    pub(super) fn movement(&self, device: DeviceId) -> Option<Move> {
        let phone = self.phones.get(&device)?;
        let old = phone.target.as_ref()?;
        let b = &self.destination(old).ok()?.binding;
        if b.generation == old.generation {
            return None;
        }
        let next = Target {
            agent: b.agent.clone(),
            generation: b.generation,
            changed: true,
            ..old.clone()
        };
        Some(Move {
            device,
            id: phone.id,
            lease: phone.lease.clone(),
            epoch: phone.epoch,
            old: old.clone(),
            next,
        })
    }

    pub(super) fn missing(&self, t: &Target) -> String {
        if self.destination(t).err() == Some(STALE) {
            "Agent is gone"
        } else {
            "Waiting for verified history"
        }
        .into()
    }
}

impl Move {
    pub(super) fn matches(&self, target: &Target) -> bool {
        self.next == *target
    }
    fn check(&self, hub: &Hub, auth: &Auth, store: &Store) -> Result<()> {
        if !auth.paired()?.contains(&self.device) {
            return Err(STALE);
        }
        if store
            .sessions()
            .map_err(|_| DOWN)?
            .remaining(self.id, clock::now())
            .is_none()
        {
            return Err(STALE);
        }
        let mut state = hub.lock()?;
        let phone = state.phone(self.device, self.id, &self.lease)?;
        if phone.epoch != self.epoch || phone.target.as_ref() != Some(&self.old) {
            return Err(STALE);
        }
        if state.destination(&self.old)?.binding.generation != self.next.generation {
            return Err(STALE);
        }
        Ok(())
    }

    pub(super) fn apply(self, hub: &Hub, auth: &Auth, store: &Store) -> Result<()> {
        self.check(hub, auth, store)?;
        auth.write(self.next.audit(self.device, Action::Handover))?;
        let result = self.check(hub, auth, store).and_then(|()| {
            hub.install(
                self.device,
                self.id,
                &self.lease,
                self.epoch,
                self.next.clone(),
            )
        });
        if result.is_err() {
            auth.note(self.next.audit(self.device, Action::Denied));
        }
        result
    }
}
