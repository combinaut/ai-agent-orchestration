use super::{
    auth::{Auth, Reply, Request},
    clock,
    jobs::Jobs,
    secret,
    site::Site,
    store::Store,
};
use crate::domain::remote::DeviceId;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request as HttpRequest, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::{Next, from_fn_with_state},
    response::{Html, Response},
    routing::{get, post},
};
use std::sync::Arc;
use tower_sessions::{Expiry, Session, SessionManagerLayer, cookie::SameSite};

const CSP: &str = "default-src 'none'; script-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

#[derive(Clone)]
struct App {
    site: Arc<Site>,
    auth: Arc<Auth>,
    jobs: Jobs,
}

pub(super) fn router(site: Site, auth: Auth) -> Router {
    let app = App {
        site: Arc::new(site),
        auth: Arc::new(auth),
        jobs: Jobs::default(),
    };
    let sessions = SessionManagerLayer::new(Store::default())
        .with_name("__Host-hello")
        .with_secure(true)
        .with_http_only(true)
        .with_same_site(SameSite::Strict)
        .with_expiry(Expiry::OnInactivity(time::Duration::minutes(5)));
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
    let csrf = if let Some(value) = session
        .get::<String>("csrf")
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?
    {
        value
    } else {
        let token = secret().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        session
            .insert("csrf", &token)
            .await
            .map_err(|_| StatusCode::FORBIDDEN)?;
        token
    };
    Ok(Html(
        include_str!("index.html").replace("CSRF_TOKEN", &csrf),
    ))
}

async fn authenticate(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(request): Json<Request>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let csrf = session
        .get::<String>("csrf")
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?
        .ok_or(StatusCode::FORBIDDEN)?;
    if !exact(&headers, "x-csrf", &csrf) {
        return Err(StatusCode::FORBIDDEN);
    }
    let work = move || app.auth.process(csrf, request, clock::now());
    match app.jobs.run(work).await?? {
        Reply::Json(value) => Ok(Json(value)),
        Reply::SignedIn(device) => {
            finish_login(&session, device).await?;
            Ok(Json(serde_json::Value::Null))
        }
    }
}

async fn finish_login(session: &Session, device: DeviceId) -> Result<(), StatusCode> {
    session
        .cycle_id()
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?;
    session
        .insert("device", device)
        .await
        .map_err(|_| StatusCode::FORBIDDEN)
}

async fn signed_in(session: &Session) -> Result<DeviceId, StatusCode> {
    let device = session.get::<DeviceId>("device").await;
    device.ok().flatten().ok_or(StatusCode::FORBIDDEN)
}

async fn hello(State(app): State<App>, session: Session) -> Result<&'static str, StatusCode> {
    let device = signed_in(&session).await?;
    if !app.auth.is_paired(device)? {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok("hello")
}

#[test]
fn sign_in_rotates_session_and_rejects_old_cookie() {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let device = DeviceId::from_random([1; 16]);
            let store = Arc::new(Store::default());
            let session = Session::new(None, store.clone(), None);
            session.insert("csrf", "token").await.unwrap();
            session.save().await.unwrap();
            let old = session.id().unwrap();
            finish_login(&session, device).await.unwrap();
            session.save().await.unwrap();
            let current = session.id().unwrap();
            assert_ne!(old, current);
            assert_eq!(
                signed_in(&Session::new(Some(current), store.clone(), None)).await,
                Ok(device)
            );
            assert_eq!(
                signed_in(&Session::new(Some(old), store, None)).await,
                Err(StatusCode::FORBIDDEN)
            );
        });
}
