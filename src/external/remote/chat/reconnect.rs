use super::{DeviceId, Duration, Id, Instant, Result, STALE, State, Target};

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

    /// Without the agent in the list, the one agent in its `seat` is the target.
    pub(super) fn selection(
        &self,
        device: DeviceId,
        id: Id,
        agent: &str,
        seat: Option<u64>,
    ) -> Result<Target> {
        let last = self.previous.get(&device).filter(|v| {
            v.id == id && v.target.selected == agent && v.at.elapsed() < Duration::from_secs(60)
        });
        let source = match last {
            Some(v) => self.destination(&v.target)?,
            None => match (self.source(agent), seat) {
                (Err(STALE), Some(role)) => self.destination(&seated(agent, role))?,
                (source, _) => source?,
            },
        };
        let b = &source.binding;
        Ok(Target {
            agent: b.agent.clone(),
            role: b.role,
            generation: b.generation,
            selected: agent.into(),
            changed: b.agent != agent
                || last.is_some_and(|v| v.target.changed || v.target.generation != b.generation),
        })
    }

    pub(super) fn confirm(&self, device: DeviceId, id: Id, target: &Target) -> bool {
        if self.phones.get(&device).is_some_and(|p| p.target.is_some()) {
            return self.movement(device).is_some_and(|m| m.matches(target));
        }
        self.selection(device, id, &target.selected, Some(target.role))
            .is_ok_and(|next| &next == target)
    }
}

fn seated(agent: &str, role: u64) -> Target {
    Target {
        selected: agent.into(),
        agent: agent.into(),
        role,
        generation: 0,
        changed: false,
    }
}
