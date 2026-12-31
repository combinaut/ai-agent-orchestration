use super::{App, exact};
use crate::{
    domain::remote::DeviceId,
    external::remote::{clock, devices::Listed, login, pages, sessions::Look, sessions::Sessions},
};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};
use std::time::Duration;
use tower_sessions::Session;

/// A signed-in browser of a paired device.
struct Visitor {
    csrf: String,
    left: Duration,
    device: DeviceId,
    devices: Vec<Listed>,
}

impl Visitor {
    fn signed(&self) -> pages::Signed<'_> {
        pages::Signed {
            csrf: &self.csrf,
            left: self.left,
        }
    }
}

/// Ends a session that is over or whose device left.
async fn visitor(app: &App, session: &Session, look: Look) -> Result<Option<Visitor>, StatusCode> {
    let Ok(device) = login::device(session).await else {
        return Ok(None);
    };
    let devices = app.auth.devices()?;
    let paired = devices.iter().any(|one| one.id == device);
    let left = login::time_left(session, &app.sessions, clock::now(), look)?;
    let Some(left) = left.filter(|_| paired) else {
        login::end(session).await?;
        return Ok(None);
    };
    Ok(Some(Visitor {
        csrf: login::csrf(session).await?,
        left,
        device,
        devices,
    }))
}

fn answer(page: maud::Html) -> Response {
    Html(page.into_string()).into_response()
}

fn to_start() -> Response {
    Redirect::to("/").into_response()
}

/// Does not count as activity, because pages come here by themselves.
pub(super) async fn start(
    State(app): State<App>,
    session: Session,
) -> Result<Response, StatusCode> {
    if visitor(&app, &session, Sessions::remaining)
        .await?
        .is_some()
    {
        return Ok(Redirect::to("/todo").into_response());
    }
    let csrf = login::open(&session).await?;
    Ok(answer(pages::sign_in(&csrf)))
}

pub(super) async fn todo(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if visitor(&app, &session, look(&headers)).await?.is_none() {
        return Ok(to_start());
    }
    let published = app.agents.latest().await;
    let Some(visitor) = visitor(&app, &session, Sessions::remaining).await? else {
        return Ok(to_start());
    };
    let page = pages::todo::page(&visitor.signed(), &published.todo);
    Ok(answer(page))
}

pub(super) async fn agents(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if visitor(&app, &session, look(&headers)).await?.is_none() {
        return Ok(to_start());
    }
    let published = app.agents.latest().await;
    let Some(visitor) = visitor(&app, &session, Sessions::remaining).await? else {
        return Ok(to_start());
    };
    let page = pages::agents::page(
        &visitor.signed(),
        &published.snapshot,
        published.todo.total_count(),
    );
    Ok(answer(page))
}

pub(super) async fn prs(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if visitor(&app, &session, look(&headers)).await?.is_none() {
        return Ok(to_start());
    }
    let published = app.agents.latest().await;
    let Some(visitor) = visitor(&app, &session, Sessions::remaining).await? else {
        return Ok(to_start());
    };
    let page = pages::prs::page(
        &visitor.signed(),
        &published.prs,
        published.todo.total_count(),
    );
    Ok(answer(page))
}

pub(super) async fn safety(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if visitor(&app, &session, look(&headers)).await?.is_none() {
        return Ok(to_start());
    }
    let auth = app.auth.clone();
    let glance = app.jobs.run(move || auth.glance()).await?;
    let published = app.agents.latest().await;
    let Some(visitor) = visitor(&app, &session, Sessions::remaining).await? else {
        return Ok(to_start());
    };
    let page = pages::safety::page(
        &visitor.signed(),
        &visitor.devices,
        visitor.device,
        glance.as_ref(),
        published.todo.total_count(),
    );
    Ok(answer(page))
}

pub(super) async fn legacy_safety(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if visitor(&app, &session, look(&headers)).await?.is_none() {
        return Ok(to_start());
    }
    Ok(Redirect::to("/safety").into_response())
}

pub(super) async fn pair(session: Session) -> Result<Response, StatusCode> {
    let csrf = login::open(&session).await?;
    Ok(answer(pages::pair(&csrf)))
}

/// Only same-origin and direct visits count as activity.
fn look(headers: &HeaderMap) -> Look {
    let from = |site| exact(headers, "sec-fetch-site", site);
    if from("same-origin") || from("none") {
        Sessions::touch
    } else {
        Sessions::remaining
    }
}
