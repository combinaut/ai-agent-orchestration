use super::{App, Session, chat::current, message::refuse};
use crate::{
    domain::remote::{
        DeviceId,
        message::{ChatIds, valid_id},
    },
    external::remote::{
        clock,
        http::checked_csrf,
        log::{Error, Log, uploads::Key},
    },
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode as Code, Uri},
    response::{IntoResponse, Response},
};
use std::time::Duration;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::external::remote::http) struct Picture {
    id: String,
    file: String,
    large: bool,
}

async fn lookup<T: Send + 'static>(
    app: App,
    session: Session,
    headers: HeaderMap,
    uri: Uri,
    work: impl FnOnce(&Log, DeviceId) -> Result<T, Error> + Send + 'static,
) -> Result<T, Response> {
    checked_csrf(&session, &headers).await.map_err(refuse)?;
    let (device, _) = current(&app, &session).await.map_err(refuse)?;
    if uri.query().is_some() {
        return Err(refuse(Code::BAD_REQUEST));
    }
    let log = app.auth.log.clone();
    let job = app.previews.run(move || work(&log, device));
    let value = tokio::time::timeout(Duration::from_secs(2), job)
        .await
        .map_err(|_| refuse(Code::SERVICE_UNAVAILABLE))?
        .map_err(refuse)?
        .map_err(|_| refuse(Code::SERVICE_UNAVAILABLE))?;
    current(&app, &session).await.map_err(refuse)?;
    Ok(value)
}

pub(in crate::external::remote::http) async fn files(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    uri: Uri,
    Json(body): Json<ChatIds>,
) -> Result<Response, Response> {
    if !(1..=16).contains(&body.ids.len()) || !body.ids.iter().all(|id| valid_id(id)) {
        return Err(refuse(Code::UNPROCESSABLE_ENTITY));
    }
    let groups = lookup(app, session, headers, uri, move |log, device| {
        log.cards(device, body.ids, clock::seconds())
    })
    .await?;
    Ok(Json(groups).into_response())
}

pub(in crate::external::remote::http) async fn image(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    uri: Uri,
    Json(body): Json<Picture>,
) -> Result<Response, Response> {
    if !valid_id(&body.id) || !valid_id(&body.file) {
        return Err(refuse(Code::UNPROCESSABLE_ENTITY));
    }
    let data = lookup(app, session, headers, uri, move |log, device| {
        let key = Key {
            device,
            draft: body.id,
            item: body.file,
        };
        log.picture(&key, body.large, clock::seconds())
    })
    .await?
    .ok_or_else(|| refuse(Code::NOT_FOUND))?;
    Ok(([("content-type", "image/jpeg")], data).into_response())
}
