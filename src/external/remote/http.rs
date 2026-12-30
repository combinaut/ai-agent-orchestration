mod visits;

use super::{
    auth::{Auth, Reply, Request},
    clock,
    jobs::Jobs,
    login,
    site::Site,
    store::Store,
};
use crate::domain::remote::Event;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request as HttpRequest, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::{Next, from_fn_with_state},
    response::Response,
    routing::{get, post},
};
use std::{sync::Arc, time::Duration};
use tower_sessions::{Expiry, Session, SessionManagerLayer, cookie::SameSite};

const CSP: &str = "default-src 'none'; script-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

mod progress;
pub(super) use progress::Progress;

#[derive(Clone)]
pub(super) struct App {
    progress: Arc<std::sync::Mutex<Progress>>,
    pub(super) site: Arc<Site>,
    pub(super) auth: Arc<Auth>,
    jobs: Jobs,
    pub(super) sessions: Store,
}

impl App {
    pub(super) fn new(site: Site, auth: Auth) -> Self {
        Self {
            progress: Arc::default(),
            site: Arc::new(site),
            auth: Arc::new(auth),
            jobs: Jobs::default(),
            sessions: Store::default(),
        }
    }

    pub(super) fn clear_progress(&self) {
        if let Ok(mut p) = self.progress.lock() {
            *p = Progress::default();
        }
    }
    pub(super) fn progress(&self) -> Progress {
        self.progress
            .lock()
            .map_or_else(|_| Progress::default(), |p| *p)
    }

    /// Ends the sessions of devices that left, once per second.
    pub(super) async fn follow_devices(self) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.end_left_sessions();
        }
    }

    /// Changes nothing while the device file cannot be read; every request is refused then.
    fn end_left_sessions(&self) {
        let (Ok(paired), Ok(mut sessions)) = (self.auth.paired(), self.sessions.sessions()) else {
            return;
        };
        sessions.sweep(&paired, clock::now());
    }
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
        .route(
            "/app.js",
            get(|| async {
                (
                    [("content-type", "text/javascript")],
                    include_str!("app.js"),
                )
            }),
        )
        .route("/auth", post(authenticate))
        .route("/signout", post(sign_out))
        .route("/pair", get(visits::pair))
        .route("/devices", get(visits::devices))
        .route("/log", get(visits::log))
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
        response
            .headers_mut()
            .insert(key, axum::http::HeaderValue::from_static(value));
    }
    Ok(response)
}

async fn checked_csrf(session: &Session, headers: &HeaderMap) -> Result<String, StatusCode> {
    let csrf = login::csrf(session).await?;
    let sent = exact(headers, "x-csrf", &csrf);
    sent.then_some(csrf).ok_or(StatusCode::FORBIDDEN)
}

async fn authenticate(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(request): Json<Request>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let csrf = checked_csrf(&session, &headers).await?;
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
            login::sign_in(&session, device).await?;
            if app.auth.just_registered(device)
                && let Ok(mut p) = app.progress.lock()
            {
                p.sign_in();
            }
            Ok(Json(serde_json::Value::Null))
        }
    }
}

async fn sign_out(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Json<()>, StatusCode> {
    let device = login::device(&session).await?;
    checked_csrf(&session, &headers).await?;
    login::end(&session).await?;
    let note = move || app.auth.note(Event::SignedOut(device));
    app.jobs.run_later(note).await?;
    Ok(Json(()))
}
