use super::{Published, SessionStream, sse_frame};

type Live = (
    &'static str,
    fn(&Published) -> u64,
    fn(&Published) -> serde_json::Result<String>,
);

/// Each event has its own `rev`.
pub(super) const LIVE: [Live; 4] = [
    ("todo", |p| p.todo.rev, |p| serde_json::to_string(&p.todo)),
    (
        "agents",
        |p| p.snapshot.rev,
        |p| serde_json::to_string(&p.snapshot),
    ),
    ("prs", |p| p.prs.rev, |p| serde_json::to_string(&p.prs)),
    (
        "machine",
        |p| p.machine.rev,
        |p| serde_json::to_string(&p.machine),
    ),
];

impl SessionStream {
    /// Checks the session again before each event, because a slow phone delays the next one.
    pub(super) async fn push_changed(&mut self, published: &Published) -> bool {
        for (slot, (event, rev, json)) in LIVE.into_iter().enumerate() {
            let rev = Some(rev(published));
            if self.sent[slot] == rev {
                continue;
            }
            let Ok(json) = json(published) else {
                return false;
            };
            if !self.check_or_lock().await || !self.send(sse_frame(event, &json)).await {
                return false;
            }
            self.sent[slot] = rev;
        }
        true
    }
}
