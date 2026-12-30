use super::{secret, sessions::DEVICE, store::Store};
use crate::domain::remote::DeviceId;
use axum::http::StatusCode;
use std::time::Duration;
use tower_sessions::Session;

const CSRF: &str = "csrf";

/// Fails for a browser without a session.
pub(super) async fn csrf(session: &Session) -> Result<String, StatusCode> {
    let token = session.get(CSRF).await.ok().flatten();
    token.ok_or(StatusCode::FORBIDDEN)
}

async fn set_new_csrf(session: &Session) -> Result<String, StatusCode> {
    let token = secret().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let set = session.insert(CSRF, &token).await;
    set.map_err(|_| StatusCode::FORBIDDEN)?;
    Ok(token)
}

/// Without room the browser gets no session.
async fn save(session: &Session) -> Result<(), StatusCode> {
    if session.save().await.is_ok() {
        return Ok(());
    }
    session.clear().await;
    Err(StatusCode::TOO_MANY_REQUESTS)
}

/// Gives a new browser a session when there is room.
pub(super) async fn open(session: &Session) -> Result<String, StatusCode> {
    if let Ok(token) = csrf(session).await {
        return Ok(token);
    }
    let token = set_new_csrf(session).await?;
    save(session).await?;
    Ok(token)
}

/// Gives the browser a new session id and a new token.
pub(super) async fn sign_in(session: &Session, device: DeviceId) -> Result<(), StatusCode> {
    let refused = |_| StatusCode::FORBIDDEN;
    session.cycle_id().await.map_err(refused)?;
    session.insert(DEVICE, device).await.map_err(refused)?;
    set_new_csrf(session).await?;
    save(session).await
}

pub(super) async fn device(session: &Session) -> Result<DeviceId, StatusCode> {
    let device = session.get(DEVICE).await.ok().flatten();
    device.ok_or(StatusCode::FORBIDDEN)
}

/// Counts as activity of a signed-in session.
pub(super) fn renew(session: &Session, store: &Store, now: Duration) -> Result<(), StatusCode> {
    let mut sessions = store
        .sessions()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let renewed = session.id().is_some_and(|id| sessions.touch(id, now));
    renewed.then_some(()).ok_or(StatusCode::FORBIDDEN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::external::remote::clock;
    use std::sync::Arc;

    fn run(test: impl Future<Output = ()>) {
        let runtime = tokio::runtime::Builder::new_current_thread().build();
        runtime.unwrap().block_on(test);
    }

    #[test]
    fn sign_in_rotates_session_and_rejects_old_cookie() {
        run(async {
            let phone = DeviceId::from_random([1; 16]);
            let store = Arc::new(Store::default());
            let session = Session::new(None, store.clone(), None);
            let token = open(&session).await.unwrap();
            session.save().await.unwrap();
            let old = session.id();
            sign_in(&session, phone).await.unwrap();
            session.save().await.unwrap();
            assert_ne!(old, session.id());
            let current = Session::new(session.id(), store.clone(), None);
            assert_eq!(device(&current).await, Ok(phone));
            assert_ne!(csrf(&current).await.unwrap(), token);
            let old = Session::new(old, store, None);
            assert_eq!(device(&old).await, Err(StatusCode::FORBIDDEN));
        });
    }

    #[test]
    fn renewing_moves_the_idle_limit() {
        run(async {
            let store = Store::default();
            let session = Session::new(None, Arc::new(store.clone()), None);
            open(&session).await.unwrap();
            session.save().await.unwrap();
            let after = |seconds| clock::now() + Duration::from_secs(seconds);
            renew(&session, &store, after(240)).unwrap();
            let id = session.id().unwrap();
            assert!(store.sessions().unwrap().load(id, after(500)).is_some());
            let late = renew(&session, &store, after(600));
            assert_eq!(late, Err(StatusCode::FORBIDDEN));
        });
    }
}
