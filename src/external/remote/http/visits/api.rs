use super::{
    App, HeaderMap, Session, Sessions, State, StatusCode, login, pages::safety::data::Safety,
    visitor,
};
use crate::external::remote::http::checked_csrf;
use axum::Json;

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(in crate::external::remote::http) struct SessionInfo {
    signed_in: bool,
    csrf: String,
    seconds_left: u64,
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
        },
        None => SessionInfo {
            signed_in: false,
            csrf: login::open(&session).await?,
            seconds_left: 0,
        },
    };
    Ok(Json(info))
}

/// The only API call that restarts the idle time. Answers with the seconds left.
pub(in crate::external::remote::http) async fn activity(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Json<u64>, StatusCode> {
    checked_csrf(&session, &headers).await?;
    let current = visitor(&app, &session, Sessions::touch).await?;
    let left = current.ok_or(StatusCode::UNAUTHORIZED)?.left;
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
    Ok(Json(Safety::new(&v.devices, v.device, glance.as_ref())))
}

#[test]
fn export_remote_types() {
    use crate::domain::remote::{
        agents::AgentsSnapshot, machine::MachineSnapshot, prs::PrsSnapshot, todo::TodoSnapshot,
    };
    use ts_rs::{Config, TS};

    let dir = std::env::var_os("TS_RS_EXPORT_DIR").unwrap_or_else(|| "web/remote/src/types".into());
    let config = Config::default().with_large_int("number").with_out_dir(dir);
    SessionInfo::export_all(&config).unwrap();
    Safety::export_all(&config).unwrap();
    AgentsSnapshot::export_all(&config).unwrap();
    PrsSnapshot::export_all(&config).unwrap();
    TodoSnapshot::export_all(&config).unwrap();
    MachineSnapshot::export_all(&config).unwrap();
}
