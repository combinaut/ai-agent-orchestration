pub(super) mod api;
pub(super) mod chat;
pub(super) mod message;
pub(super) mod previews;
pub(super) mod shown;
pub(super) mod upload;

use super::App;
use crate::{
    domain::remote::DeviceId,
    external::remote::{clock, devices::Listed, login, sessions::Sessions},
};
use axum::http::StatusCode;
use std::time::Duration;
use tower_sessions::{Session, session::Id};

/// A signed-in browser of a paired device.
struct Visitor {
    csrf: String,
    left: Duration,
    device: DeviceId,
    devices: Vec<Listed>,
}

/// Ends a session that is over or whose device left.
async fn visitor(
    app: &App,
    session: &Session,
    look: impl FnOnce(&mut Sessions, Id, Duration) -> Option<Duration>,
) -> Result<Option<Visitor>, StatusCode> {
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
