mod app;
mod assets;
mod progress;
mod visits;

use super::{
    auth::{Reply, Request},
    clock, login, stream,
};
pub(super) use app::App;
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Request as HttpRequest, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::{Next, from_fn_with_state},
    response::{Redirect, Response},
    routing::{get, post},
};
pub(super) use progress::Progress;
use std::sync::Arc;
use tokio::sync::OwnedSemaphorePermit;
use tower_sessions::{Expiry, Session, SessionManagerLayer, cookie::SameSite};

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; manifest-src 'self'; img-src 'self'";

/// The app reads its tab, or the pairing view, from the address.
const PAGES: [&str; 7] = [
    "/", "/todo", "/agents", "/prs", "/machine", "/safety", "/pair",
];

async fn to_safety() -> Redirect {
    Redirect::to("/safety")
}

pub(super) fn router(app: App) -> Router {
    let sessions = SessionManagerLayer::new(app.sessions.clone())
        .with_name("__Host-orch")
        .with_secure(true)
        .with_http_only(true)
        .with_same_site(SameSite::Strict)
        .with_expiry(Expiry::OnSessionEnd);
    let pages = PAGES.into_iter().fold(Router::new(), |router, path| {
        router.route(path, get(assets::page))
    });
    pages
        .route("/devices", get(to_safety))
        .route("/log", get(to_safety))
        .merge(assets::routes())
        .route("/api/session", get(visits::api::session))
        .route("/api/activity", post(visits::api::activity))
        .route("/api/safety", get(visits::api::safety))
        .route("/api/chat", post(visits::chat::select))
        .route("/api/chat/upload", post(visits::upload::handle))
        .route("/api/chat/shown", post(visits::shown::image))
        .route("/api/chat/files", post(visits::previews::files))
        .route("/api/chat/preview", post(visits::previews::image))
        .route("/api/chat/send", post(visits::message::send))
        .route("/api/chat/sent", post(visits::message::sent))
        .route("/api/chat/earlier", post(visits::chat::earlier))
        .route("/api/stream", get(stream::open))
        .route("/auth", post(authenticate))
        .route("/signout", post(sign_out))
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
    State(App {
        site,
        auth,
        progress,
        ..
    }): State<App>,
    req: HttpRequest,
    next: Next,
) -> Result<Response, StatusCode> {
    let headers = req.headers();
    let wrong = site
        .login
        .as_ref()
        .is_some_and(|v| !exact(headers, "tailscale-user-login", v));
    if let Ok(mut p) = progress.lock() {
        p.wrong = wrong;
    }
    if !exact(headers, "host", &site.host)
        || wrong
        || (req.method() == Method::POST && !exact(headers, "origin", &site.origin))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    auth.check()?;
    if matches!(req.uri().path(), "/" | "/pair")
        && let Ok(mut p) = progress.lock()
    {
        p.page = true;
    }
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
    let stay = app.stay()?;
    let register = matches!(request, Request::Register(_));
    let auth = app.auth.clone();
    let work = move || auth.process(csrf, request, clock::now());
    match app.jobs.run(work).await?? {
        Reply::Json(value) => {
            if register && let Ok(mut p) = app.progress.lock() {
                p.register();
            }
            Ok(Json(value))
        }
        Reply::SignedIn(device) => {
            login::sign_in(&session, device, stay).await?;
            if app.auth.just_registered(device)
                && let Ok(mut p) = app.progress.lock()
            {
                p.sign_in();
            }
            Ok(Json(serde_json::Value::Null))
        }
    }
}

/// Succeeds for a browser that is not signed in.
async fn sign_out(
    State(app): State<App>,
    Extension(permit): Extension<Arc<OwnedSemaphorePermit>>,
    session: Session,
    headers: HeaderMap,
) -> Result<Json<()>, StatusCode> {
    let Ok(device) = login::device(&session).await else {
        return Ok(Json(()));
    };
    checked_csrf(&session, &headers).await?;
    login::end(&session).await?;
    app.agents.on_lockout();
    let (jobs, store) = (app.jobs.clone(), app.sessions.clone());
    let end = move || {
        let kept = store.keep();
        app.auth
            .log
            .sign_out(device)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        kept.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
    };
    let cleanup = tokio::spawn(async move {
        let _permit = permit;
        jobs.run_later(end).await?
    });
    cleanup
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    Ok(Json(()))
}
