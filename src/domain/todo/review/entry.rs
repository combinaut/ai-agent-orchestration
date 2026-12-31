use super::{DAY, MAX_GAP, Question};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    pub(super) generation: i64,
    #[serde(default)]
    pub(super) receiver: String,
    #[serde(default)]
    pub(super) pending: bool,
    pub(super) confirmed: Option<i64>,
    pub(super) elapsed: i64,
    pub(super) last_live: Option<i64>,
}

impl Entry {
    pub(super) fn new(q: &Question, receiver: &str) -> Self {
        Self {
            generation: q.generation,
            receiver: receiver.into(),
            pending: true,
            confirmed: None,
            elapsed: 0,
            last_live: None,
        }
    }

    pub(super) fn confirm(&mut self, now: i64) {
        self.pending = false;
        self.confirmed = Some(now);
        self.elapsed = 0;
        self.last_live = None;
    }

    pub(super) fn observe(&mut self, now: i64, receiver: Option<&str>) {
        if self.pending || self.confirmed.is_some() || self.elapsed >= DAY {
            return;
        }
        if receiver != Some(&self.receiver) {
            self.last_live = None;
            self.pending = receiver.is_some();
            return;
        }
        if let Some(at) = self.last_live.replace(now) {
            let gap = now.saturating_sub(at);
            if (0..=MAX_GAP).contains(&gap) {
                self.elapsed = self.elapsed.saturating_add(gap).min(DAY);
            }
        }
    }
}
