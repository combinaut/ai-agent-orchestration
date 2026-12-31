use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const DAY: i64 = 86400;
const MAX_GAP: i64 = 120;
const RETRY: i64 = 900;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Review {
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

#[derive(Serialize, Deserialize)]
struct Entry {
    generation: i64,
    confirmed: Option<i64>,
    elapsed: i64,
    last_live: Option<i64>,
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

impl Entry {
    fn new(q: &Question, now: i64) -> Self {
        Self {
            generation: q.generation,
            confirmed: None,
            elapsed: 0,
            last_live: Some(now),
        }
    }

    fn confirm(&mut self, now: i64) {
        self.confirmed = Some(now);
        self.elapsed = 0;
        self.last_live = None;
    }

    fn tick(&mut self, now: i64) {
        if self.confirmed.is_some() {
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

impl Review {
    pub(crate) fn empty(&self) -> bool {
        self.entries.is_empty()
            && self.sent.is_empty()
            && self.attempts.is_empty()
            && self.missing.is_empty()
    }

    pub(crate) fn retain(&mut self, current: impl Fn(&str) -> bool) {
        self.entries.retain(|id, _| current(id));
    }

    pub(crate) fn visible(&self, id: &str) -> bool {
        self.entries.get(id).is_none_or(|entry| entry.elapsed < DAY)
    }

    pub(crate) fn observe(&mut self, live: &[Question], now: i64) -> Vec<String> {
        self.sent.retain(|_, at| now.saturating_sub(*at) < DAY);
        self.attempts
            .retain(|_, at| now.saturating_sub(*at) < RETRY);
        self.missing
            .retain(|_, pause| now.saturating_sub(pause.next) < DAY);
        let mut seen = std::collections::BTreeSet::new();
        let mut owners = Vec::new();
        for q in live {
            seen.insert(&q.id);
            self.update(q, now);
            if self.due(q, now)
                && !self.attempts.contains_key(&q.owner)
                && self
                    .missing
                    .get(&q.owner)
                    .is_none_or(|pause| now >= pause.next)
            {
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

    fn update(&mut self, q: &Question, now: i64) {
        let Some(entry) = self.entries.get_mut(&q.id) else {
            return;
        };
        if entry.generation != q.generation {
            self.entries.remove(&q.id);
            return;
        }
        entry.tick(now);
    }

    pub(crate) fn due(&self, q: &Question, now: i64) -> bool {
        if self
            .sent
            .get(&q.owner)
            .is_some_and(|at| now.saturating_sub(*at) < DAY)
        {
            return false;
        }
        let since = match self.entries.get(&q.id) {
            None => q.generation,
            Some(entry) => match entry.confirmed {
                Some(at) => at,
                None => return false,
            },
        };
        now.saturating_sub(since) >= 2 * DAY
    }

    pub(crate) fn delivered(&mut self, batch: &[Question], now: i64) {
        for q in batch {
            self.sent.insert(q.owner.clone(), now);
            self.entries.insert(q.id.clone(), Entry::new(q, now));
        }
    }

    pub(crate) fn reserve(&mut self, owner: &str, now: i64) {
        self.sent.insert(owner.into(), now);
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

    pub(crate) fn failed(&mut self, owner: &str) {
        self.sent.remove(owner);
    }

    pub(crate) fn keep(&mut self, q: &Question, now: i64) -> bool {
        let Some(entry) = self.entries.get_mut(&q.id) else {
            return false;
        };
        if entry.generation != q.generation {
            return false;
        }
        entry.confirm(now);
        true
    }
}

#[cfg(test)]
mod tests;
