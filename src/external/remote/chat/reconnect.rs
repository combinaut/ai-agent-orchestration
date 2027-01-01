use super::{DeviceId, Duration, Id, Instant, Result, State, Target};

pub(super) struct Last {
    id: Id,
    pub(super) target: Target,
    at: Instant,
}

impl State {
    pub(super) fn depart(&mut self, device: DeviceId) {
        let Some(phone) = self.phones.remove(&device) else {
            return;
        };
        let Some(target) = phone.target else { return };
        self.end(device, &target);
        self.previous
            .retain(|_, v| v.at.elapsed() < Duration::from_secs(60));
        if self.previous.len() < 8 {
            self.previous.insert(
                device,
                Last {
                    id: phone.id,
                    target,
                    at: Instant::now(),
                },
            );
        }
    }

    pub(super) fn selection(&self, device: DeviceId, id: Id, agent: &str) -> Result<Target> {
        let last = self.previous.get(&device).filter(|v| {
            v.id == id && v.target.selected == agent && v.at.elapsed() < Duration::from_secs(60)
        });
        let source = match last {
            Some(v) => self.destination(&v.target)?,
            None => self.source(agent)?,
        };
        let b = &source.binding;
        Ok(Target {
            agent: b.agent.clone(),
            role: b.role,
            generation: b.generation,
            selected: agent.into(),
            changed: last.is_some_and(|v| v.target.changed || v.target.generation != b.generation),
        })
    }

    pub(super) fn confirm(&self, device: DeviceId, id: Id, target: &Target) -> bool {
        if self.phones.get(&device).is_some_and(|p| p.target.is_some()) {
            return self.movement(device).is_some_and(|m| m.matches(target));
        }
        self.selection(device, id, &target.selected)
            .is_ok_and(|next| &next == target)
    }
}
