mod chat;
mod entry;
use entry::Entry;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const DAY: i64 = 86400;
const MAX_GAP: i64 = 120;
const RETRY: i64 = 900;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Review {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    holds: BTreeMap<String, i64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    chat_ready: BTreeMap<String, bool>,
    entries: BTreeMap<String, Entry>,
    attempts: BTreeMap<String, i64>,
    sent: BTreeMap<String, i64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    missing: BTreeMap<String, Pause>,
}

#[derive(Serialize, Deserialize)]
struct Pause {
    delay: i64,
    next: i64,
}

pub(crate) struct Question {
    pub id: String,
    pub owner: String,
    pub generation: i64,
}

impl Question {
    pub(crate) fn token(&self) -> String {
        let hash = Sha256::digest(format!("{}\0{}", self.id, self.generation));
        hex::encode(&hash[..8])
    }
}

impl Review {
    pub(crate) fn empty(&self) -> bool {
        self.holds.is_empty()
            && self.entries.is_empty()
            && self.sent.is_empty()
            && self.attempts.is_empty()
            && self.missing.is_empty()
    }

    pub(crate) fn retain(&mut self, current: impl Fn(&str) -> bool) {
        self.holds.retain(|id, _| current(id));
        self.chat_ready.retain(|id, _| current(id));
        self.entries.retain(|id, _| current(id));
    }

    pub(crate) fn visible(&self, id: &str) -> bool {
        self.entries.get(id).is_none_or(|entry| entry.elapsed < DAY)
    }

    fn ready(&self, q: &Question, now: i64) -> bool {
        self.due(q, now)
            && !self.attempts.contains_key(&q.owner)
            && self
                .missing
                .get(&q.owner)
                .is_none_or(|pause| now >= pause.next)
    }

    pub(crate) fn observe(
        &mut self,
        live: &[Question],
        now: i64,
        receiver: impl Fn(&str) -> Option<String>,
    ) -> Vec<String> {
        self.sent.retain(|_, at| now.saturating_sub(*at) < DAY);
        self.attempts
            .retain(|_, at| now.saturating_sub(*at) < RETRY);
        self.missing
            .retain(|_, pause| now.saturating_sub(pause.next) < DAY);
        let mut receivers = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut owners = Vec::new();
        for q in live {
            seen.insert(&q.id);
            if !self.held(&q.id) && self.entries.contains_key(&q.id) {
                let id = receivers
                    .entry(&q.owner)
                    .or_insert_with(|| receiver(&q.owner));
                self.update(q, now, id.as_deref());
            }
            if self.ready(q, now) {
                self.attempts.insert(q.owner.clone(), now);
                owners.push(q.owner.clone());
            }
        }
        for (id, entry) in &mut self.entries {
            if !seen.contains(id) {
                entry.last_live = None;
            }
        }
        owners
    }

    fn update(&mut self, q: &Question, now: i64, receiver: Option<&str>) {
        let Some(entry) = self.entries.get_mut(&q.id) else {
            return;
        };
        if entry.generation != q.generation {
            self.entries.remove(&q.id);
            return;
        }
        entry.observe(now, receiver);
    }

    pub(crate) fn due(&self, q: &Question, now: i64) -> bool {
        if self.held(&q.id) {
            return self.chat_ready.get(&q.id) == Some(&true);
        }
        if self
            .sent
            .get(&q.owner)
            .is_some_and(|at| now.saturating_sub(*at) < DAY)
        {
            return false;
        }
        let since = match self.entries.get(&q.id) {
            None | Some(Entry { pending: true, .. }) => q.generation,
            Some(entry) => match entry.confirmed {
                Some(at) => at,
                None => return false,
            },
        };
        now.saturating_sub(since) >= 2 * DAY
    }

    pub(crate) fn reserve(&mut self, batch: &[Question], receiver: &str, now: i64) {
        for q in batch {
            self.chat_ready.remove(&q.id);
            self.sent.insert(q.owner.clone(), now);
            let mut entry = Entry::new(q, receiver);
            if let Some(old) = self.entries.get(&q.id) {
                entry.confirmed = old.confirmed;
                entry.elapsed = old.elapsed;
            }
            self.entries.insert(q.id.clone(), entry);
        }
    }

    pub(crate) fn finish(&mut self, batch: &[Question], now: i64, delivered: bool) {
        for q in batch {
            let Some(entry) = self.entries.get_mut(&q.id) else {
                continue;
            };
            if !entry.pending || entry.generation != q.generation {
                continue;
            }
            entry.pending = false;
            if delivered {
                entry.confirmed = None;
                entry.elapsed = entry.elapsed.min(DAY - 4 * 3600);
                entry.last_live = Some(now);
                continue;
            }
            self.sent.remove(&q.owner);
            if self.holds.contains_key(&q.id) {
                self.chat_ready.insert(q.id.clone(), true);
            }
            if entry.elapsed > 0 {
                entry.pending = true;
            } else if entry.confirmed.is_none() {
                self.entries.remove(&q.id);
            }
        }
    }

    pub(crate) fn unbound(&mut self, owner: &str, now: i64) -> bool {
        self.attempts.remove(owner);
        let delay = self.missing.get(owner).map_or(RETRY, |pause| {
            pause.delay.saturating_mul(2).clamp(RETRY, DAY)
        });
        let pause = Pause {
            delay,
            next: now.saturating_add(delay),
        };
        self.missing.insert(owner.into(), pause).is_none()
    }

    pub(crate) fn rebound(&mut self, owner: &str) -> bool {
        self.missing.remove(owner).is_some()
    }
}

#[cfg(test)]
mod tests;
