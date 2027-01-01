use super::{App, Session, Sessions, StatusCode, visitor};
use crate::{
    domain::remote::{
        DeviceId,
        chat::{ChatEarlier, ChatEvent, ChatSelection},
    },
    external::remote::http::checked_csrf,
};
use axum::{Json, extract::State, http::HeaderMap};
use tower_sessions::session::Id;

pub(super) async fn current(app: &App, s: &Session) -> Result<(DeviceId, Id), StatusCode> {
    let visitor = visitor(app, s, Sessions::remaining)
        .await?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok((visitor.device, s.id().ok_or(StatusCode::UNAUTHORIZED)?))
}

pub(in crate::external::remote::http) async fn select(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<ChatSelection>,
) -> Result<StatusCode, StatusCode> {
    checked_csrf(&session, &headers).await?;
    let (device, id) = current(&app, &session).await?;
    let (hub, auth) = (app.chat.clone(), app.auth.clone());
    app.jobs
        .run(move || hub.select(&auth, device, id, body))
        .await??;
    current(&app, &session).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(in crate::external::remote::http) async fn earlier(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    Json(body): Json<ChatEarlier>,
) -> Result<Json<ChatEvent>, StatusCode> {
    checked_csrf(&session, &headers).await?;
    let (device, id) = current(&app, &session).await?;
    let event = app.chat.earlier(device, id, body).await?;
    current(&app, &session).await?;
    Ok(Json(event))
}
