//! How long sessions stay, and what the file keeps of them.
use super::{DEVICE, Row, Sessions};
use crate::{
    domain::remote::{Deadline, Stay},
    external::remote::{kept::KeptSession, login::CSRF, secret},
};
use std::{collections::HashMap, time::Duration};
use tower_sessions::session::Id;

const RENEW_PAUSE: Duration = Duration::from_hours(1);

impl Sessions {
    pub(in crate::external::remote) fn stay(&self) -> Stay {
        self.stay
    }

    /// A shorter time counts at once, a longer one from the next use on.
    pub(in crate::external::remote) fn set_stay(&mut self, stay: Stay) {
        self.stay = stay;
        for row in self.rows.iter_mut().filter(|row| row.device.is_some()) {
            row.deadline.shorten(stay.limit);
        }
    }

    /// Whether the cookie and the file need a new end: once per hour, and after a longer limit.
    pub(in crate::external::remote) fn takes_renewal(&mut self, id: Id, now: Duration) -> bool {
        let Some(row) = self.live(id, now).filter(|row| row.device.is_some()) else {
            return false;
        };
        let (at, limit) = row.renewed;
        if now.saturating_sub(at) < RENEW_PAUSE && row.deadline.limit() <= limit {
            return false;
        }
        row.renewed = (now, row.deadline.limit());
        self.changed = true;
        true
    }

    /// Returns whether the file has to be written.
    pub(in crate::external::remote) fn take_change(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub(in crate::external::remote) fn is_changed(&self) -> bool {
        self.changed
    }

    pub(in crate::external::remote) fn mark_changed(&mut self) {
        self.changed = true;
    }

    pub(in crate::external::remote) fn to_keep(&self, now: Duration) -> Vec<KeptSession> {
        let keep = |row: &Row| {
            let idle = row.deadline.idle(now);
            let device = row.device?;
            Some(KeptSession {
                key: row.key.clone(),
                device,
                mark: self.marks.get(&device).cloned(),
                idle: idle.as_secs() + u64::from(idle.subsec_nanos() > 0),
                limit: row.deadline.limit().as_secs(),
            })
        };
        self.rows.iter().filter_map(keep).collect()
    }

    /// Takes a kept session that has time left. It gets a new token.
    pub(in crate::external::remote) fn resume(
        &mut self,
        kept: KeptSession,
        elapsed: Duration,
        now: Duration,
    ) {
        if let Some(mark) = kept.mark {
            self.marks.insert(kept.device, mark);
        }
        let idle = Duration::from_secs(kept.idle).saturating_add(elapsed);
        let mut deadline = Deadline::resumed(now, idle, Duration::from_secs(kept.limit));
        deadline.shorten(self.stay.limit);
        let device = serde_json::to_value(kept.device);
        let (Ok(device), Ok(token), false) = (device, secret(), deadline.is_over(now)) else {
            return;
        };
        let data = HashMap::from([(DEVICE.into(), device), (CSRF.into(), token.into())]);
        let row = Row::new(kept.key, data, Some(kept.device), deadline, now);
        self.rows.push(row);
    }
}
