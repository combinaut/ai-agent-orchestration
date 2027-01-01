use super::{App, Session, StatusCode as Code, chat::current};
use crate::{
    domain::remote::{
        DeviceId, Window,
        message::{ChatIds, ChatSend, ChatSent, valid_id},
    },
    external::remote::{clock, http::checked_csrf, peers},
    paths::Paths,
};
use axum::{
    Json,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::external::remote::http) struct Rates(HashMap<DeviceId, (Window, Window)>);

fn admit(app: &App, device: DeviceId, send: bool) -> Result<(), Code> {
    let paired = app.auth.paired()?;
    let mut rates = app.rates.lock().map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    rates.0.retain(|id, _| paired.contains(id));
    let windows = rates
        .0
        .entry(device)
        .or_insert_with(|| (Window::new(12, 60), Window::new(60, 60)));
    let rate = if send { &mut windows.0 } else { &mut windows.1 };
    rate.allow(clock::now())
        .then_some(())
        .ok_or(Code::TOO_MANY_REQUESTS)
}

fn refuse(code: Code) -> Response {
    if code == Code::TOO_MANY_REQUESTS {
        return (code, [("retry-after", "60")]).into_response();
    }
    code.into_response()
}

pub(in crate::external::remote::http) async fn send(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<ChatSend>,
) -> Result<Json<ChatSent>, Response> {
    checked_csrf(&session, &headers).await.map_err(refuse)?;
    let (device, id) = current(&app, &session).await.map_err(refuse)?;
    admit(&app, device, true).map_err(refuse)?;
    if !body.valid() {
        return Err(refuse(Code::UNPROCESSABLE_ENTITY));
    }
    let copy = app.clone();
    let work = move || {
        copy.auth.log.send(device, &body, clock::seconds(), || {
            target(&copy, device, id, &body)
        })
    };
    let sent = app.jobs.run(work).await.and_then(|v| v).map_err(refuse)?;
    current(&app, &session).await.map_err(refuse)?;
    Ok(Json(sent))
}

pub(in crate::external::remote::http) async fn sent(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<ChatIds>,
) -> Result<Json<Vec<ChatSent>>, Response> {
    checked_csrf(&session, &headers).await.map_err(refuse)?;
    let (device, _) = current(&app, &session).await.map_err(refuse)?;
    admit(&app, device, false).map_err(refuse)?;
    if !(1..=16).contains(&body.ids.len()) || !body.ids.iter().all(|s| valid_id(s)) {
        return Err(refuse(Code::UNPROCESSABLE_ENTITY));
    }
    let log = app.auth.log.clone();
    let work = move || log.status(device, &body.ids, clock::seconds());
    let sent = app
        .jobs
        .run(work)
        .await
        .map_err(refuse)?
        .map_err(|_| refuse(Code::SERVICE_UNAVAILABLE))?;
    current(&app, &session).await.map_err(refuse)?;
    Ok(Json(sent))
}

fn target(
    app: &App,
    device: DeviceId,
    id: tower_sessions::session::Id,
    body: &ChatSend,
) -> Result<u64, Code> {
    app.sessions
        .sessions()
        .map_err(|_| Code::SERVICE_UNAVAILABLE)?
        .remaining(id, clock::now())
        .ok_or(Code::UNAUTHORIZED)?;
    let paired = app
        .auth
        .file
        .load()
        .map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    if !paired.iter().any(|d| d.id == device) {
        return Err(Code::UNAUTHORIZED);
    }
    let binding = app.chat.target(device, id, body)?;
    let paths = Paths::from_env().map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    peers::route(&paths, &binding).ok_or(Code::FAILED_DEPENDENCY)?;
    Ok(binding.role)
}
