use super::{App, Session, StatusCode as Code, chat::current};
use crate::external::remote::log::Refusal;
use crate::{
    domain::remote::{
        DeviceId, Window,
        message::{ChatIds, ChatSend, ChatSent, valid_id},
    },
    external::remote::{clock, http::checked_csrf},
    paths::Paths,
};
use axum::{
    Json,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use std::{collections::HashMap, time::Duration};

#[derive(Default)]
pub(in crate::external::remote::http) struct Rates(HashMap<DeviceId, (Window, Window)>);

fn admit(app: &App, device: DeviceId, send: bool) -> Result<(), Code> {
    let paired = app.auth.paired()?;
    let mut rates = app.rates.lock().map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    rates.0.retain(|id, _| paired.contains(id));
    rates.check(device, send, clock::now())
}

pub(super) fn admit_upload(app: &App, device: DeviceId, upload: bool) -> Result<(), Code> {
    let paired = app.auth.paired()?;
    let mut rates = app
        .media_rates
        .lock()
        .map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    rates.0.retain(|id, _| paired.contains(id));
    rates.check(device, upload, clock::now())
}

impl Rates {
    fn check(&mut self, device: DeviceId, send: bool, now: Duration) -> Result<(), Code> {
        let windows = self
            .0
            .entry(device)
            .or_insert_with(|| (Window::new(12, 60), Window::new(60, 60)));
        let rate = if send { &mut windows.0 } else { &mut windows.1 };
        rate.allow(now).then_some(()).ok_or(Code::TOO_MANY_REQUESTS)
    }
}

#[test]
fn mailbox_limits_are_per_route() {
    let mut rates = Rates::default();
    let device = DeviceId::from_random([1; 16]);
    let refused = Err(Code::TOO_MANY_REQUESTS);
    for i in 0..24 {
        let expected = if i < 12 { Ok(()) } else { refused };
        assert_eq!(rates.check(device, true, Duration::ZERO), expected);
    }
    for i in 0..120 {
        let expected = if i < 60 { Ok(()) } else { refused };
        assert_eq!(rates.check(device, false, Duration::ZERO), expected);
    }
    for send in [true, false] {
        assert_eq!(rates.check(device, send, Duration::from_secs(60)), Ok(()));
    }
    assert_eq!(
        rate_refusal(Code::TOO_MANY_REQUESTS).headers()["retry-after"],
        "60"
    );
}

pub(super) fn refuse(code: Code) -> Response {
    if matches!(code, Code::TOO_MANY_REQUESTS | Code::SERVICE_UNAVAILABLE) {
        return (code, [("retry-after", "1")]).into_response();
    }
    code.into_response()
}

pub(super) fn rate_refusal(code: Code) -> Response {
    if code == Code::TOO_MANY_REQUESTS {
        return (code, [("retry-after", "60")]).into_response();
    }
    refuse(code)
}

pub(in crate::external::remote::http) async fn send(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<ChatSend>,
) -> Result<Json<ChatSent>, Response> {
    checked_csrf(&session, &headers).await.map_err(refuse)?;
    let (device, id) = current(&app, &session).await.map_err(refuse)?;
    admit(&app, device, true).map_err(rate_refusal)?;
    if body.files.len() > 4 {
        return Err(refuse(Code::PAYLOAD_TOO_LARGE));
    }
    if !body.valid() {
        return Err(refuse(Code::UNPROCESSABLE_ENTITY));
    }
    let copy = app.clone();
    let work = move || {
        copy.auth.log.submit(device, &body, clock::seconds(), || {
            target(&copy, device, id, &body)
        })
    };
    let sent = app
        .jobs
        .run_soon(work)
        .await
        .map_err(refuse)?
        .map_err(|e| match e {
            Refusal::Status(code) => refuse(code),
            Refusal::Missing(body) => (Code::CONFLICT, Json(body)).into_response(),
        })?;
    current(&app, &session).await.map_err(refuse)?;
    Ok(Json(activity(&app, sent)))
}

pub(in crate::external::remote::http) async fn sent(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<ChatIds>,
) -> Result<Json<Vec<ChatSent>>, Response> {
    checked_csrf(&session, &headers).await.map_err(refuse)?;
    let (device, _) = current(&app, &session).await.map_err(refuse)?;
    admit(&app, device, false).map_err(rate_refusal)?;
    if !(1..=16).contains(&body.ids.len()) || !body.ids.iter().all(|s| valid_id(s)) {
        return Err(refuse(Code::UNPROCESSABLE_ENTITY));
    }
    let log = app.auth.log.clone();
    let work = move || log.status(device, &body.ids, clock::seconds());
    let sent = app
        .jobs
        .run_soon(work)
        .await
        .map_err(refuse)?
        .map_err(|_| refuse(Code::SERVICE_UNAVAILABLE))?;
    current(&app, &session).await.map_err(refuse)?;
    Ok(Json(
        sent.into_iter().map(|row| activity(&app, row)).collect(),
    ))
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
    app.chat
        .routes
        .route(&paths, &binding)
        .map_err(|()| Code::SERVICE_UNAVAILABLE)?
        .ok_or(Code::FAILED_DEPENDENCY)?;
    Ok(binding.role)
}

fn activity(app: &App, row: ChatSent) -> ChatSent {
    use crate::domain::remote::agents::AgentState;
    row.activity(|role| matches!(app.chat.holder(role), Ok(Some(agent)) if agent.state == AgentState::Working))
}
