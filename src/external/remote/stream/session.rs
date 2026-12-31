use super::{Screen, WRITE_TIMEOUT, sse_frame};
use crate::{
    domain::remote::DeviceId,
    external::remote::{clock, http::App, login, sessions::Sessions},
    watchers::remote::{Published, StreamLease},
};
use hyper::body::Bytes;
use std::{sync::Arc, time::Duration};
use tokio::{sync::mpsc, time::Instant};
use tower_sessions::Session;

const KEEPALIVE: Duration = Duration::from_secs(15);

pub(super) struct SessionStream {
    app: App,
    session: Session,
    device: DeviceId,
    screen: Screen,
    lease: StreamLease,
    tx: mpsc::Sender<Bytes>,
    deadline: Instant,
    keepalive: tokio::time::Interval,
    last_rev: u64,
    last_badge: Option<usize>,
}

impl SessionStream {
    pub(super) async fn new_run(
        app: App,
        session: Session,
        device: DeviceId,
        screen: Screen,
        lease: StreamLease,
        tx: mpsc::Sender<Bytes>,
        lifetime: Duration,
    ) {
        let now = Instant::now();
        let mut me = Self {
            app,
            session,
            device,
            screen,
            lease,
            tx,
            deadline: now + lifetime,
            keepalive: tokio::time::interval_at(now + KEEPALIVE, KEEPALIVE),
            last_rev: 0,
            last_badge: None,
        };
        let Some(first) = me.wait_initial().await else {
            return;
        };
        if !me.check_initial_or_lock().await {
            return;
        }
        if me.push_snapshot(&first, true).await {
            while me.step().await {}
        }
    }

    async fn push_snapshot(&mut self, published: &Published, force: bool) -> bool {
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

    async fn wait_initial(&mut self) -> Option<Arc<Published>> {
        let refresh = self.app.agents.latest();
        tokio::pin!(refresh);
        loop {
            tokio::select! {
                () = self.tx.closed() => return None,
                () = tokio::time::sleep_until(self.deadline) => {
                    let _ = self.on_deadline().await;
                    return None;
                }
                changed = self.lease.lockout.changed() => {
                    if !self.on_lockout(changed.is_ok()).await {
                        return None;
                    }
                }
                snap = &mut refresh => return Some(snap),
            }
        }
    }

    async fn check_initial_or_lock(&self) -> bool {
        let paired = self
            .app
            .auth
            .paired()
            .is_ok_and(|list| list.contains(&self.device));
        if paired && self.session_live() && Instant::now() < self.deadline {
            return true;
        }
        if !paired || !self.session_live() {
            let _ = self.send(sse_frame("locked", "")).await;
        }
        false
    }

    async fn step(&mut self) -> bool {
        let Ok(keep_going) = tokio::time::timeout_at(self.deadline, self.wait_event()).await else {
            return self.on_deadline().await;
        };
        keep_going
    }

    async fn wait_event(&mut self) -> bool {
        tokio::select! {
            () = self.tx.closed() => false,
            changed = self.lease.lockout.changed() => self.on_lockout(changed.is_ok()).await,
            changed = self.lease.updates.changed() => self.on_update(changed.is_ok()).await,
            _ = self.keepalive.tick() => self.on_keepalive().await,
        }
    }

    async fn on_deadline(&self) -> bool {
        let _ = self.check_or_lock().await;
        false
    }

    async fn on_lockout(&self, ok: bool) -> bool {
        ok && self.check_or_lock().await
    }

    async fn on_update(&mut self, ok: bool) -> bool {
        if !ok || !self.check_or_lock().await {
            return false;
        }
        let published = self.lease.updates.borrow_and_update().clone();
        self.push_snapshot(&published, false).await
    }

    async fn on_keepalive(&self) -> bool {
        self.check_or_lock().await && self.send(Bytes::from_static(b": \n\n")).await
    }

    async fn check_or_lock(&self) -> bool {
        if self.still_valid() {
            return true;
        }
        let _ = self.send(sse_frame("locked", "")).await;
        false
    }

    async fn send(&self, frame: Bytes) -> bool {
        tokio::time::timeout(WRITE_TIMEOUT, self.tx.send(frame))
            .await
            .is_ok_and(|res| res.is_ok())
    }

    fn still_valid(&self) -> bool {
        let paired = self
            .lease
            .lockout
            .borrow()
            .1
            .as_ref()
            .is_none_or(|list| list.contains(&self.device));
        paired && self.session_live()
    }

    fn session_live(&self) -> bool {
        login::time_left(
            &self.session,
            &self.app.sessions,
            clock::now(),
            Sessions::remaining,
        )
        .ok()
        .flatten()
        .is_some()
    }
}
