use super::{App, Session, Sessions, StatusCode, visitor};
use crate::{
    domain::remote::{DeviceId, todo::TodoStatus},
    external::{
        remote::http::checked_csrf,
        todo::submit::{self, Failure, Submission},
    },
};
use axum::{
    Json,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(in crate::external::remote::http) struct Gate {
    attempts: Mutex<Vec<(DeviceId, Instant)>>,
    writer: Mutex<()>,
}

impl Gate {
    fn admit(&self, device: DeviceId, now: Instant) -> Result<(), StatusCode> {
        let mut attempts = self
            .attempts
            .lock()
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        attempts.retain(|(_, at)| now.saturating_duration_since(*at) < Duration::from_secs(60));
        if attempts.len() >= 30 || attempts.iter().filter(|(id, _)| *id == device).count() >= 12 {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        attempts.push((device, now));
        Ok(())
    }
}

pub(in crate::external::remote::http) async fn answer(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<Submission>,
) -> Result<Response, StatusCode> {
    write(app, session, headers, body, false).await
}

pub(in crate::external::remote::http) async fn wake(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<Submission>,
) -> Result<Response, StatusCode> {
    write(app, session, headers, body, true).await
}

async fn write(
    app: App,
    session: Session,
    headers: HeaderMap,
    body: Submission,
    wake: bool,
) -> Result<Response, StatusCode> {
    checked_csrf(&session, &headers).await?;
    let v = visitor(&app, &session, Sessions::remaining)
        .await?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    body.validate(wake).map_err(|_| StatusCode::BAD_REQUEST)?;
    let device = v.device;
    let name = label(&v)?;
    let id = session.id().ok_or(StatusCode::UNAUTHORIZED)?;
    let sessions = app.sessions.clone();
    app.todo.admit(device, Instant::now())?;
    let live = published(&app, &body).await;
    let gate = app.todo.clone();
    let auth = app.auth.clone();
    let result = app
        .jobs
        .run(move || {
            let _permit = gate.writer.try_lock().map_err(|_| Failure::Busy)?;
            submit::submit(&body, &name, live, || {
                auth.paired().is_ok_and(|ids| ids.contains(&device))
                    && sessions
                        .sessions()
                        .is_ok_and(|mut store| store.remaining(id, super::clock::now()).is_some())
            })
        })
        .await?;
    if let Err(error) = result {
        return Ok(problem(error));
    }
    app.agents.refresh_todo();
    Ok(Json(json!({"status":if wake {"awake"} else {"queued"}})).into_response())
}

fn label(v: &super::Visitor) -> Result<String, StatusCode> {
    let device = v.device;
    let label = v
        .devices
        .iter()
        .find(|d| d.id == device)
        .ok_or(StatusCode::UNAUTHORIZED)?
        .name
        .as_str();
    Ok(format!("{label} ({})", &device.uuid().to_string()[..8]))
}

async fn published(app: &App, body: &Submission) -> bool {
    let current = app.agents.latest().await;
    let snapshot = &current.todo;
    matches!(snapshot.status, TodoStatus::Live)
        && snapshot.failures.is_empty()
        && snapshot
            .questions
            .iter()
            .chain(&snapshot.merges)
            .chain(snapshot.later.iter().flatten())
            .any(|item| {
                item.id == body.id
                    && item
                        .answer
                        .as_ref()
                        .is_some_and(|a| a.version == body.version)
            })
}

fn problem(error: Failure) -> Response {
    let (status, message) = match error {
        Failure::Changed => (
            StatusCode::CONFLICT,
            "This question changed. Open it again.",
        ),
        Failure::Answered => (StatusCode::CONFLICT, "Already answered."),
        Failure::Reused => (
            StatusCode::CONFLICT,
            "This answer does not match your first reply.",
        ),
        Failure::Invalid => (StatusCode::BAD_REQUEST, "Check your answer."),
        Failure::Busy => (StatusCode::SERVICE_UNAVAILABLE, "Try again shortly."),
        Failure::Denied => (StatusCode::UNAUTHORIZED, "Sign in again."),
    };
    (status, Json(json!({"message":message}))).into_response()
}

#[test]
fn overload_recovers_after_one_minute() {
    let gate = Gate::default();
    let now = Instant::now();
    let device = |i| DeviceId::from_random([i; 16]);
    let accepted = (0..300)
        .filter(|i| {
            gate.admit(device(u8::try_from(i % 3).unwrap()), now)
                .is_ok()
        })
        .count();
    assert_eq!(accepted, 30);
    let later = now + Duration::from_secs(60);
    for _ in 0..12 {
        gate.admit(device(0), later).unwrap();
    }
    assert!(gate.admit(device(0), later).is_err());
}
