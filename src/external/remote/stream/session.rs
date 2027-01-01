mod push;

use super::{WRITE_TIMEOUT, sse_frame};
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
    lease: StreamLease,
    tx: mpsc::Sender<super::Pending>,
    deadline: Instant,
    keepalive: Instant,
    chat_tick: tokio::time::Interval,
    last_chat: Option<String>,
    sent: [Option<u64>; push::LIVE.len()],
}

impl SessionStream {
    pub(super) async fn new_run(
        app: App,
        session: Session,
        device: DeviceId,
        lease: StreamLease,
        tx: mpsc::Sender<super::Pending>,
        lifetime: Duration,
    ) {
        let now = Instant::now();
        let mut me = Self {
            app,
            session,
            device,
            lease,
            tx,
            deadline: now + lifetime,
            keepalive: now + KEEPALIVE,
            chat_tick: tokio::time::interval(Duration::from_secs(1)),
            last_chat: None,
            sent: [None; push::LIVE.len()],
        };
        let Some(first) = me.wait_initial().await else {
            return;
        };
        if !me.check_initial_or_lock().await {
            return;
        }
        if !me.push_changed(&first).await {
            return;
        }
        me.run_chat().await;
    }
    async fn run_chat(&mut self) {
        let Some(id) = self.session.id() else { return };
        let Ok(key) = self.app.chat.connect(self.device, id) else {
            return;
        };
        self.chat_tick
            .set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        if self.send(sse_frame("chat-lease", &key)).await {
            while self.step().await {}
        }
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

        if !paired || !self.session_live() {
            let _ = self.send(sse_frame("locked", "")).await;
            return false;
        }
        Instant::now() < self.deadline
    }

    async fn step(&mut self) -> bool {
        let Ok(keep_going) = tokio::time::timeout_at(self.deadline, self.wait_event()).await else {
            return self.on_deadline().await;
        };
        keep_going
    }

    async fn wait_event(&mut self) -> bool {
        tokio::select! {
            _ = self.chat_tick.tick()=>self.on_tick().await,
            () = self.tx.closed() => false,
            changed = self.lease.lockout.changed() => self.on_lockout(changed.is_ok()).await,
            changed = self.lease.updates.changed() => self.on_update(changed.is_ok()).await,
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
        self.push_changed(&published).await
    }

    async fn on_tick(&mut self) -> bool {
        if Instant::now() < self.keepalive {
            return self.push_chat().await;
        }
        self.keepalive = Instant::now() + KEEPALIVE;
        if !self.push_chat().await {
            return false;
        }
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
        tokio::time::timeout(
            WRITE_TIMEOUT,
            self.tx.send(super::Pending {
                bytes: frame,
                valid: None,
            }),
        )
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

impl Drop for SessionStream {
    fn drop(&mut self) {
        self.app.chat.disconnect(self.device);
    }
}
