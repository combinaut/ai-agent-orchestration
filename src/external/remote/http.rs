use super::{
    auth::{Auth, Request},
    secret,
    site::Site,
    store::Store,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request as HttpRequest, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::{Next, from_fn_with_state},
    response::{Html, Response},
    routing::{get, post},
};
use std::sync::Arc;
use tokio::sync::Mutex;
use tower_sessions::{Expiry, Session, SessionManagerLayer, cookie::SameSite};

const CSP: &str = "default-src 'none'; script-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

pub(super) fn router(site: Site, auth: Auth) -> Router {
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
        .layer(from_fn_with_state(Arc::new(site), guard))
        .with_state(Arc::new(Mutex::new(auth)))
}

fn exact(headers: &HeaderMap, key: &str, value: &str) -> bool {
    let mut values = headers.get_all(key).iter();
    values.next().is_some_and(|v| v == value) && values.next().is_none()
}

async fn guard(
    State(site): State<Arc<Site>>,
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
    State(auth): State<Arc<Mutex<Auth>>>,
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
    let verify = matches!(request, Request::Verify(_));
    let mut guard = auth
        .try_lock_owned()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let value = tokio::task::spawn_blocking(move || guard.process(csrf, request))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    if verify {
        finish_login(&session).await?;
    }
    Ok(Json(value))
}

async fn finish_login(session: &Session) -> Result<(), StatusCode> {
    session
        .cycle_id()
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?;
    session
        .insert("verified", true)
        .await
        .map_err(|_| StatusCode::FORBIDDEN)
}

async fn hello(session: Session) -> Result<&'static str, StatusCode> {
    if session
        .get::<bool>("verified")
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?
        != Some(true)
    {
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
            let store = Arc::new(Store::default());
            let session = Session::new(None, store.clone(), None);
            session.insert("csrf", "token").await.unwrap();
            session.save().await.unwrap();
            let old = session.id().unwrap();
            finish_login(&session).await.unwrap();
            session.save().await.unwrap();
            let current = session.id().unwrap();
            assert_ne!(old, current);
            assert_eq!(
                hello(Session::new(Some(current), store.clone(), None)).await,
                Ok("hello")
            );
            assert_eq!(
                hello(Session::new(Some(old), store, None)).await,
                Err(StatusCode::FORBIDDEN)
            );
        });
}
