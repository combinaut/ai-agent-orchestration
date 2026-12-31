mod session;

use super::{clock, http::App, login, sessions::Sessions};
use axum::{
    body::Body,
    extract::{Extension, State},
    http::{HeaderValue, StatusCode, Uri},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Screen {
    /// The JSON of all four live screens.
    All,
    Todo,
    Agents,
    Prs,
    Machine,
    Safety,
}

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

pub(super) async fn unified(
    State(app): State<App>,
    uri: Uri,
    flag: Option<Extension<StreamFlag>>,
    session: Session,
) -> Result<Response, StatusCode> {
    let screen = match uri.query() {
        Some("screen=todo") => Screen::Todo,
        Some("screen=agents") => Screen::Agents,
        Some("screen=prs") => Screen::Prs,
        Some("screen=machine") => Screen::Machine,
        Some("screen=safety") => Screen::Safety,
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    open_stream(app, screen, flag, session).await
}

pub(super) async fn all(
    State(app): State<App>,
    flag: Option<Extension<StreamFlag>>,
    session: Session,
) -> Result<Response, StatusCode> {
    open_stream(app, Screen::All, flag, session).await
}

pub(super) async fn agents(
    State(app): State<App>,
    flag: Option<Extension<StreamFlag>>,
    session: Session,
) -> Result<Response, StatusCode> {
    open_stream(app, Screen::Agents, flag, session).await
}

async fn open_stream(
    app: App,
    screen: Screen,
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
        app, session, device, screen, lease, tx, lifetime,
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
