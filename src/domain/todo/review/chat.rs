use super::{Question, Review};

impl Review {
    pub(crate) fn held(&self, id: &str) -> bool {
        self.holds.contains_key(id)
    }

    pub(crate) fn prompt(&mut self, q: &Question, at: i64, finished: bool) {
        let checked = self
            .entries
            .get(&q.id)
            .and_then(|e| e.confirmed)
            .unwrap_or(q.generation);
        if at <= checked || !self.visible(&q.id) {
            return;
        }
        if self.held(&q.id) {
            if finished && self.chat_ready.get(&q.id) == Some(&false) {
                self.chat_ready.insert(q.id.clone(), true);
            }
            return;
        }
        self.holds.insert(q.id.clone(), at);
        self.chat_ready.insert(q.id.clone(), finished);
        self.attempts.remove(&q.owner);
    }

    pub(crate) fn keep(&mut self, q: &Question, now: i64) -> bool {
        let Some(entry) = self.entries.get_mut(&q.id) else {
            return false;
        };
        if entry.generation != q.generation {
            return false;
        }
        self.holds.remove(&q.id);
        self.chat_ready.remove(&q.id);
        entry.confirm(now);
        true
    }
}
