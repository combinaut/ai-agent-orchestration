mod session;

use super::{clock, http::App, login, sessions::Sessions};
use axum::{
    body::Body,
    extract::{Extension, State},
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use hyper::body::{Body as HttpBody, Bytes, Frame};
use session::SessionStream;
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
use tokio::sync::mpsc;
use tower_sessions::Session;

pub(super) const STREAM_MAX: Duration = Duration::from_secs(60);
pub(super) const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Default)]
pub(super) struct StreamFlag(Arc<AtomicBool>, Arc<AtomicBool>);

impl StreamFlag {
    pub(super) fn upload(&self) {
        self.1.store(true, Ordering::Release);
    }
    pub(super) fn uploading(&self) -> bool {
        self.1.load(Ordering::Acquire)
    }
    pub(super) fn mark(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(super) fn is_marked(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

struct Pending {
    bytes: Bytes,
    valid: Option<Box<dyn FnOnce() -> bool + Send>>,
}
impl Pending {
    fn deliver(self) -> Bytes {
        if self.valid.is_none_or(|check| check()) {
            self.bytes
        } else {
            Bytes::from_static(b": skipped\n\n")
        }
    }
}
struct ChannelBody(mpsc::Receiver<Pending>);

impl HttpBody for ChannelBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        self.0
            .poll_recv(cx)
            .map(|opt| opt.map(|bytes| Ok(Frame::data(bytes.deliver()))))
    }
}

/// The JSON of all four live screens.
pub(super) async fn open(
    State(app): State<App>,
    flag: Option<Extension<StreamFlag>>,
    session: Session,
) -> Result<Response, StatusCode> {
    let Ok(device) = login::device(&session).await else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    let paired_list = app.auth.paired()?;
    let paired = paired_list.contains(&device);
    let left = login::time_left(&session, &app.sessions, clock::now(), Sessions::remaining)?;
    let Some(left) = left.filter(|_| paired) else {
        let _ = login::end(&session).await;
        return Err(StatusCode::UNAUTHORIZED);
    };
    app.agents.set_paired(paired_list);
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

fn sse_response(rx: mpsc::Receiver<Pending>) -> Response {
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
