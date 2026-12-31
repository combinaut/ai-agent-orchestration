mod app;
mod assets;
mod visits;

use super::{
    auth::{Reply, Request},
    clock, login, stream,
};
use crate::domain::remote::Event;
pub(super) use app::App;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request as HttpRequest, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::{Next, from_fn_with_state},
    response::Response,
    routing::{get, post},
};
use tower_sessions::{Expiry, Session, SessionManagerLayer, cookie::SameSite};

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

async fn script() -> ([(&'static str, &'static str); 1], &'static str) {
    (
        [("content-type", "text/javascript")],
        include_str!("app.js"),
    )
}

async fn style() -> ([(&'static str, &'static str); 1], &'static str) {
    (
        [("content-type", "text/css; charset=utf-8")],
        include_str!("app.css"),
    )
}

pub(super) fn router(app: App) -> Router {
    let sessions = SessionManagerLayer::new(app.sessions.clone())
        .with_name("__Host-orch")
        .with_secure(true)
        .with_http_only(true)
        .with_same_site(SameSite::Strict)
        .with_expiry(Expiry::OnSessionEnd);
    Router::new()
        .route("/", get(visits::start))
        .route("/app.js", get(script))
        .route("/app.css", get(style))
        .route("/app/", get(assets::page))
        .route("/app/app.js", get(assets::script))
        .route("/app/app.css", get(assets::style))
        .route("/todo", get(visits::todo))
        .route("/agents", get(visits::agents))
        .route("/prs", get(visits::prs))
        .route("/machine", get(visits::machine))
        .route("/safety", get(visits::safety))
        .route("/api/session", get(visits::api::session))
        .route("/api/activity", post(visits::api::activity))
        .route("/api/safety", get(visits::api::safety))
        .route("/api/stream", get(stream::all))
        .route("/agents/stream", get(stream::agents))
        .route("/stream", get(stream::unified))
        .route("/auth", post(authenticate))
        .route("/signout", post(sign_out))
        .route("/pair", get(visits::pair))
        .route("/devices", get(visits::legacy_safety))
        .route("/log", get(visits::legacy_safety))
        .layer(DefaultBodyLimit::max(32768))
        .layer(sessions)
        .layer(from_fn_with_state(app.clone(), guard))
        .with_state(app)
}

fn exact(headers: &HeaderMap, key: &str, value: &str) -> bool {
    let mut values = headers.get_all(key).iter();
    values.next().is_some_and(|v| v == value) && values.next().is_none()
}

async fn guard(
    State(App { site, auth, .. }): State<App>,
    req: HttpRequest,
    next: Next,
) -> Result<Response, StatusCode> {
    let headers = req.headers();
    if !exact(headers, "host", &site.host)
        || site
            .login
            .as_ref()
            .is_some_and(|v| !exact(headers, "tailscale-user-login", v))
        || (req.method() == Method::POST && !exact(headers, "origin", &site.origin))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    auth.check()?;
    let mut response = next.run(req).await;
    for (key, value) in [
        ("content-security-policy", CSP),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
    ] {
        let value = axum::http::HeaderValue::from_static(value);
        response.headers_mut().entry(key).or_insert(value);
    }
    Ok(response)
}

/// Answers 410 when the token is not the one of a live session.
async fn checked_csrf(session: &Session, headers: &HeaderMap) -> Result<String, StatusCode> {
    let csrf = login::csrf(session).await.map_err(|_| StatusCode::GONE)?;
    let sent = exact(headers, "x-csrf", &csrf);
    sent.then_some(csrf).ok_or(StatusCode::GONE)
}

async fn authenticate(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(request): Json<Request>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let csrf = checked_csrf(&session, &headers).await?;
    login::renew(&session, &app.sessions, clock::now())?;
    let work = move || app.auth.process(csrf, request, clock::now());
    match app.jobs.run(work).await?? {
        Reply::Json(value) => Ok(Json(value)),
        Reply::SignedIn(device) => {
            login::sign_in(&session, device).await?;
            Ok(Json(serde_json::Value::Null))
        }
    }
}

/// Succeeds for a browser that is not signed in.
async fn sign_out(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Json<()>, StatusCode> {
    let Ok(device) = login::device(&session).await else {
        return Ok(Json(()));
    };
    checked_csrf(&session, &headers).await?;
    login::end(&session).await?;
    app.agents.on_lockout();
    let note = move || app.auth.note(Event::SignedOut(device));
    app.jobs.run_later(note).await?;
    Ok(Json(()))
}
