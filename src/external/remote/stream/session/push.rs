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

impl SessionStream {
    pub(super) async fn push_chat(&mut self) -> bool {
        let Some(event) = self.app.chat.event(self.device) else {
            return true;
        };
        let Ok(json) = serde_json::to_string(&event) else {
            return false;
        };
        if self.last_chat.as_ref() == Some(&json) {
            return true;
        }
        let frame = sse_frame("chat", &json);
        if frame.len() > 32768 || !self.check_or_lock().await {
            return false;
        }
        let next = self.pending(frame);
        self.last_chat = Some(json);
        tokio::time::timeout(super::WRITE_TIMEOUT, self.tx.send(next))
            .await
            .is_ok_and(|res| res.is_ok())
    }

    fn pending(&self, bytes: hyper::body::Bytes) -> super::super::Pending {
        let (app, session, device) = (self.app.clone(), self.session.clone(), self.device);
        let expected = bytes.clone();
        let check = move || {
            let Some(event) = app.chat.event(device) else {
                return false;
            };
            let Ok(json) = serde_json::to_string(&event) else {
                return false;
            };
            if sse_frame("chat", &json) != expected {
                return false;
            }
            let left = super::login::time_left(
                &session,
                &app.sessions,
                super::clock::now(),
                super::Sessions::remaining,
            );
            left.is_ok_and(|v| v.is_some()) && app.auth.paired().is_ok_and(|v| v.contains(&device))
        };
        super::super::Pending {
            bytes,
            valid: Some(Box::new(check)),
        }
    }
}
