use super::{Code, DOWN, DeviceId, Duration, Hub, Id, Result, STALE};
use crate::domain::remote::{chat::Binding, message::ChatSend};

impl Hub {
    pub(in crate::external::remote) fn target(
        &self,
        device: DeviceId,
        id: Id,
        body: &ChatSend,
    ) -> Result<Binding> {
        let mut state = self.lock()?;
        let phone = state.phone(device, id, &body.lease)?;
        if phone.epoch != body.epoch {
            return Err(STALE);
        }
        let target = phone.target.clone().ok_or(STALE)?;
        if state.ambiguous.contains(&target.role) {
            return Err(STALE);
        }
        let source = state.destination(&target).map_err(|err| {
            if err == STALE && !state.omitted {
                Code::NOT_FOUND
            } else {
                err
            }
        })?;
        Ok(source.binding.clone())
    }

    pub(in crate::external::remote) fn holder(&self, role: u64) -> Result<Option<Binding>> {
        let state = self.lock()?;
        if state
            .refreshed
            .is_none_or(|t| t.elapsed() > Duration::from_secs(6))
            || state.ambiguous.contains(&role)
        {
            return Err(DOWN);
        }
        let found = state.sources.values().find(|s| s.binding.role == role);
        if found.is_none() && state.omitted {
            return Err(DOWN);
        }
        Ok(found.map(|s| s.binding.clone()))
    }
}
