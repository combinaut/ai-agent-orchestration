use super::{clock, http::App, login, sessions::Sessions};
use crate::{domain::remote::DeviceId, watchers::remote::StreamLease};
use axum::{
    body::Body,
    extract::{Extension, State},
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use hyper::body::{Body as HttpBody, Bytes, Frame};
use std::{
    convert::Infallible,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};
use tokio::{sync::mpsc, time::Instant};
use tower_sessions::Session;

pub(super) const STREAM_MAX: Duration = Duration::from_secs(60);
pub(super) const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const KEEPALIVE: Duration = Duration::from_secs(15);

/// Per-connection marker so `server.rs` grants the 60 s stream timeout only to SSE responses.
#[derive(Clone, Default)]
pub(super) struct StreamFlag(Arc<AtomicBool>);

impl StreamFlag {
    pub(super) fn mark(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(super) fn is_marked(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

struct ChannelBody(mpsc::Receiver<Bytes>);

impl HttpBody for ChannelBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        self.0
            .poll_recv(cx)
            .map(|opt| opt.map(|bytes| Ok(Frame::data(bytes))))
    }
}

pub(super) async fn agents(
    State(app): State<App>,
    flag: Option<Extension<StreamFlag>>,
    session: Session,
) -> Result<Response, StatusCode> {
    let Ok(device) = login::device(&session).await else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    let paired = app.auth.paired()?.contains(&device);
    let left = login::time_left(&session, &app.sessions, clock::now(), Sessions::remaining)?;
    let Some(left) = left.filter(|_| paired) else {
        let _ = login::end(&session).await;
        return Err(StatusCode::UNAUTHORIZED);
    };
    let Some(lease) = app.agents.subscribe(device) else {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    };
    if let Some(Extension(marker)) = flag {
        marker.mark();
    }
    let (tx, rx) = mpsc::channel(1);
    let lifetime = left.min(app.stream_max);
    tokio::spawn(SessionStream::new_run(
        app, session, device, lease, tx, lifetime,
    ));
    Ok(sse_response(rx))
}

fn sse_response(rx: mpsc::Receiver<Bytes>) -> Response {
    let mut response = Body::new(ChannelBody(rx)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        "content-type",
        HeaderValue::from_static("text/event-stream; charset=utf-8"),
    );
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

fn sse_frame(event: &str, data: &str) -> Bytes {
    Bytes::from(format!("event: {event}\ndata: {data}\n\n"))
}

struct SessionStream {
    app: App,
    session: Session,
    device: DeviceId,
    lease: StreamLease,
    tx: mpsc::Sender<Bytes>,
    deadline: Instant,
    keepalive: tokio::time::Interval,
}

impl SessionStream {
    async fn new_run(
        app: App,
        session: Session,
        device: DeviceId,
        lease: StreamLease,
        tx: mpsc::Sender<Bytes>,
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
            keepalive: tokio::time::interval_at(now + KEEPALIVE, KEEPALIVE),
        };
        let first = me.app.agents.latest().await;
        if me.send(sse_frame("agents", &first.fragment)).await {
            while me.step().await {}
        }
    }

    async fn step(&mut self) -> bool {
        let Ok(keep_going) = tokio::time::timeout_at(self.deadline, self.wait_event()).await else {
            return self.on_deadline().await;
        };
        keep_going
    }

    async fn wait_event(&mut self) -> bool {
        tokio::select! {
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
        let data = self.lease.updates.borrow_and_update().fragment.clone();
        self.send(sse_frame("agents", &data)).await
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
        let Ok(paired) = self.app.auth.paired() else {
            return false;
        };
        paired.contains(&self.device)
            && login::time_left(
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
