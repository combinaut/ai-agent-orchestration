use super::{App, Session, Sessions, StatusCode, login, visitor};
use crate::{
    domain::remote::chat::opaque,
    external::remote::{clock, http::checked_csrf, safety::Safety},
};
use axum::{Json, extract::State, http::HeaderMap};
use std::time::Duration;

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(in crate::external::remote::http) struct SessionInfo {
    signed_in: bool,
    csrf: String,
    seconds_left: u64,
    /// The same for each session of one paired device.
    device: Option<String>,
}

pub(in crate::external::remote::http) async fn session(
    State(app): State<App>,
    session: Session,
) -> Result<Json<SessionInfo>, StatusCode> {
    let current = visitor(&app, &session, Sessions::remaining).await?;
    let info = match current {
        Some(v) => SessionInfo {
            signed_in: true,
            csrf: v.csrf,
            seconds_left: v.left.as_secs(),
            device: Some(format!("{:016x}", opaque(&v.device.uuid().to_string()))),
        },
        None => SessionInfo {
            signed_in: false,
            csrf: login::open(&session).await?,
            seconds_left: 0,
            device: None,
        },
    };
    Ok(Json(info))
}

/// The only API call that restarts the idle time. Takes the seconds since the last use, answers with the seconds left.
pub(in crate::external::remote::http) async fn activity(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(ago): Json<u64>,
) -> Result<Json<u64>, StatusCode> {
    checked_csrf(&session, &headers).await?;
    let ago = Duration::from_secs(ago);
    let used = move |sessions: &mut Sessions, id, now| sessions.touch(id, now, ago);
    let current = visitor(&app, &session, used).await?;
    let left = current.ok_or(StatusCode::UNAUTHORIZED)?.left;
    login::renew_cookie(&session, &app.sessions, clock::now())?;
    Ok(Json(left.as_secs()))
}

pub(in crate::external::remote::http) async fn safety(
    State(app): State<App>,
    session: Session,
) -> Result<Json<Safety>, StatusCode> {
    let signed = || visitor(&app, &session, Sessions::remaining);
    signed().await?.ok_or(StatusCode::UNAUTHORIZED)?;
    let auth = app.auth.clone();
    let glance = app.jobs.run(move || auth.glance()).await?;
    let v = signed().await?.ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Json(Safety::new(
        &v.devices,
        v.device,
        app.stay()?,
        glance.as_ref(),
    )))
}

#[test]
fn export_remote_types() {
    use crate::domain::remote::message::{ChatIds, ChatSend, ChatSent};
    use crate::domain::remote::{
        agents::AgentsSnapshot, machine::MachineSnapshot, prs::PrsSnapshot, todo::TodoSnapshot,
    };
    use ts_rs::{Config, TS};

    let dir = std::env::var_os("TS_RS_EXPORT_DIR").unwrap_or_else(|| "web/remote/src/types".into());
    let config = Config::default().with_large_int("number").with_out_dir(dir);
    SessionInfo::export_all(&config).unwrap();
    crate::domain::remote::chat::ChatEvent::export_all(&config).unwrap();
    crate::domain::remote::chat::ChatSelection::export_all(&config).unwrap();
    crate::domain::remote::chat::ChatEarlier::export_all(&config).unwrap();
    crate::domain::remote::message::ChatMissing::export_all(&config).unwrap();
    ChatSend::export_all(&config).unwrap();
    crate::domain::remote::chat::sent::ChatShown::export_all(&config).unwrap();
    ChatSent::export_all(&config).unwrap();
    ChatIds::export_all(&config).unwrap();
    Safety::export_all(&config).unwrap();
    AgentsSnapshot::export_all(&config).unwrap();
    PrsSnapshot::export_all(&config).unwrap();
    TodoSnapshot::export_all(&config).unwrap();
    MachineSnapshot::export_all(&config).unwrap();
}
