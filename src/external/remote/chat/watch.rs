mod rate;
use super::{
    Auth, BUSY, ChatEarlier, ChatEvent, ChatSelection, DOWN, DeviceId, Duration, HashSet, Hub, Id,
    Instant, ROLES, Result, STALE, Source, Target, chat,
};
use chat::Action;
pub(super) use rate::HistoryRate;

impl Hub {
    pub(in crate::external::remote) fn select(
        &self,
        auth: &Auth,
        device: DeviceId,
        id: Id,
        request: ChatSelection,
    ) -> Result<()> {
        let mut state = self.lock()?;
        let phone = state.phone(device, id, &request.lease)?;
        if request.epoch <= phone.epoch {
            return Err(STALE);
        }
        if request.agent.is_some() {
            admit(&mut phone.selected)?;
        }
        phone.requested.clone_from(&request.agent);
        phone.epoch = request.epoch;
        if let Some(old) = phone.target.take() {
            state.end(device, &old);
        }
        state.prune();
        let Some(agent) = request.agent else {
            state.previous.remove(&device);
            return Ok(());
        };
        let seat = request.seat.and_then(|s| u64::from_str_radix(&s, 16).ok());
        let target = state.selection(device, id, &agent, seat)?;
        drop(state);
        auth.write(target.audit(
            device,
            if target.changed {
                Action::Handover
            } else {
                Action::Open
            },
        ))?;
        let result = self.install(device, id, &request.lease, request.epoch, target.clone());
        if result.is_err() {
            auth.note(target.audit(device, Action::Denied));
        }
        result
    }

    pub(super) fn install(
        &self,
        device: DeviceId,
        id: Id,
        lease: &str,
        epoch: u32,
        target: Target,
    ) -> Result<()> {
        let mut state = self.lock()?;
        let binding = &state.source(&target.agent)?.binding;
        if binding.role != target.role || binding.generation != target.generation {
            return Err(STALE);
        }
        if state.ends.len() >= 24 {
            return Err(BUSY);
        }
        let roles: HashSet<_> = state
            .phones
            .iter()
            .filter(|(d, _)| **d != device)
            .filter_map(|(_, p)| p.target.as_ref())
            .map(|t| state.destination(t).map_or(&t.agent, |s| &s.binding.agent))
            .collect();
        if roles.len() >= ROLES && !roles.contains(&target.agent) {
            return Err(BUSY);
        }
        if target.changed && !state.confirm(device, id, &target) {
            return Err(STALE);
        }
        let phone = state.phone(device, id, lease)?;
        if phone.epoch != epoch {
            return Err(STALE);
        }
        phone.target = Some(target);
        state.previous.remove(&device);
        state.prune();
        Ok(())
    }

    pub(in crate::external::remote) async fn earlier(
        &self,
        device: DeviceId,
        id: Id,
        r: ChatEarlier,
    ) -> Result<ChatEvent> {
        let (source, stamp) = self.reserve(device, id, &r)?;
        let hub = self.clone();
        let guard = Reading(
            hub.clone(),
            device,
            r.lease.clone(),
            (source.binding.generation, r.before.clone()),
        );
        let job = self.history.run(move || {
            let _guard = guard;
            let capture = source.read(Some(&r.before), stamp).ok_or(STALE)?;
            let mut state = hub.lock()?;
            let phone = state.phone(device, id, &r.lease)?;
            let target = phone.target.clone().ok_or(STALE)?;
            if phone.epoch != r.epoch
                || target.generation != source.binding.generation
                || state.source(&source.binding.agent)? != &source
            {
                return Err(STALE);
            }
            Ok(ChatEvent {
                can_send: state.can_send(&target),
                agent: target.selected,
                row: Some(source.binding.agent),
                epoch: r.epoch,
                lease: r.lease,
                page: capture.page,
            })
        });
        tokio::time::timeout(Duration::from_secs(1), job)
            .await
            .map_err(|_| DOWN)??
    }

    fn reserve(
        &self,
        device: DeviceId,
        id: Id,
        r: &ChatEarlier,
    ) -> Result<(Source, Option<super::page::Stamp>)> {
        let mut state = self.lock()?;
        let phone = state.phone(device, id, &r.lease)?;
        if phone.epoch != r.epoch || phone.reading || r.before.len() > 48 {
            return Err(STALE);
        }
        let target = phone.target.clone().ok_or(STALE)?;
        state.earlier.admit(device, Instant::now())?;
        let source = state.source(&target.agent)?.clone();
        if source.binding.generation != target.generation {
            return Err(STALE);
        }
        if !state.fetching.insert((target.generation, r.before.clone())) {
            return Err(BUSY);
        }
        state.phone(device, id, &r.lease)?.reading = true;
        let stamp = state.cache.get(&target.generation).and_then(|c| c.stamp);
        Ok((source, stamp))
    }
}

struct Reading(Hub, DeviceId, String, (u64, String));
impl Drop for Reading {
    fn drop(&mut self) {
        let Ok(mut state) = self.0.lock() else { return };
        state.fetching.remove(&self.3);
        if let Some(p) = state.phones.get_mut(&self.1)
            && p.lease == self.2
        {
            p.reading = false;
        }
    }
}

fn admit(last: &mut Option<Instant>) -> Result<()> {
    if last.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
        return Err(BUSY);
    }
    *last = Some(Instant::now());
    Ok(())
}

#[test]
fn one_selection_per_second_recovers_at_the_boundary() {
    let mut last = None;
    admit(&mut last).unwrap();
    assert_eq!(admit(&mut last), Err(BUSY));
    last = Instant::now().checked_sub(Duration::from_secs(1));
    admit(&mut last).unwrap();
}
