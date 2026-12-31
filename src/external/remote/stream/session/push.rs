use super::{Published, Screen, SessionStream, sse_frame};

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
    pub(super) async fn push_snapshot(&mut self, published: &Published, force: bool) -> bool {
        let frame = match self.screen {
            Screen::Agents => Some(("agents", published.snapshot.rev, &published.fragment)),
            Screen::Todo => Some(("todo", published.todo.rev, &published.todo_fragment)),
            Screen::Prs => Some(("prs", published.prs.rev, &published.prs_fragment)),
            Screen::Machine => Some((
                "machine",
                published.machine.rev,
                &published.machine_fragment,
            )),
            Screen::Safety => None,
            Screen::All => return self.push_changed(published).await,
        };
        if let Some((event, rev, html)) = frame
            && (force || rev != self.last_rev)
        {
            self.last_rev = rev;
            if !self.send(sse_frame(event, html)).await {
                return false;
            }
        }
        let badge = published.todo.total_count();
        if force || self.last_badge != Some(badge) {
            self.last_badge = Some(badge);
            return self.send(sse_frame("badge", &badge.to_string())).await;
        }
        true
    }

    /// Checks the session again before each event, because a slow phone delays the next one.
    async fn push_changed(&mut self, published: &Published) -> bool {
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
