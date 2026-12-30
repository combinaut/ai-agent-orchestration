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
    response::{Html, Response},
    routing::{get, post},
};
use std::{sync::Arc, time::Duration};
use tower_sessions::{Expiry, Session, SessionManagerLayer, cookie::SameSite};

const CSP: &str = "default-src 'none'; script-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

#[derive(Clone)]
pub(super) struct App {
    site: Arc<Site>,
    auth: Arc<Auth>,
    jobs: Jobs,
    pub(super) sessions: Store,
}

impl App {
    pub(super) fn new(site: Site, auth: Auth) -> Self {
        Self {
            site: Arc::new(site),
            auth: Arc::new(auth),
            jobs: Jobs::default(),
            sessions: Store::default(),
        }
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
        .with_name("__Host-hello")
        .with_secure(true)
        .with_http_only(true)
        .with_same_site(SameSite::Strict)
        .with_expiry(Expiry::OnSessionEnd);
    Router::new()
        .route("/", get(page))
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
        .route("/hello", get(hello))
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
        response
            .headers_mut()
            .insert(key, axum::http::HeaderValue::from_static(value));
    }
    Ok(response)
}

async fn page(session: Session) -> Result<Html<String>, StatusCode> {
    let csrf = login::open(&session).await?;
    Ok(Html(
        include_str!("index.html").replace("CSRF_TOKEN", &csrf),
    ))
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
    let work = move || app.auth.process(csrf, request, clock::now());
    match app.jobs.run(work).await?? {
        Reply::Json(value) => Ok(Json(value)),
        Reply::SignedIn(device) => {
            login::sign_in(&session, device).await?;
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
    let ended = session.flush().await;
    ended.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let note = move || app.auth.note(Event::SignedOut(device));
    app.jobs.run_later(note).await?;
    Ok(Json(()))
}

async fn hello(State(app): State<App>, session: Session) -> Result<&'static str, StatusCode> {
    let device = login::device(&session).await?;
    if !app.auth.paired()?.contains(&device) {
        return Err(StatusCode::FORBIDDEN);
    }
    login::renew(&session, &app.sessions, clock::now())?;
    Ok("hello")
}
