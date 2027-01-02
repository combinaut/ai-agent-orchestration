mod cache;
mod source;
#[cfg(test)]
mod tests;
use super::{
    App, Session,
    chat::current,
    message::{rate_refusal, refuse},
};
use crate::{
    domain::remote::{
        DeviceId, Window,
        chat::sent::{ChatShown, LARGE},
        message::MIB,
    },
    external::remote::{
        chat::shown::{Picture, Selection},
        clock,
        http::checked_csrf,
        log::{Log, cards::SMALL},
    },
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode as Code, Uri},
    response::{IntoResponse, Response},
};
use source::snapshot;
use std::{
    collections::HashMap,
    time::{Duration, Instant, SystemTime},
};

const DEADLINE: Duration = Duration::from_secs(8);
const REQUESTS: u8 = 120;
const BUSY: Code = Code::TOO_MANY_REQUESTS;
const STALE: Code = Code::CONFLICT;

#[derive(Default)]
pub(in crate::external::remote::http) struct Rates(HashMap<DeviceId, Window>);

impl Rates {
    fn allow(&mut self, device: DeviceId, now: Duration) -> bool {
        self.0
            .entry(device)
            .or_insert_with(|| Window::new(REQUESTS, 60))
            .allow(now)
    }
}

fn admit(app: &App, device: DeviceId) -> Result<(), Code> {
    let paired = app.auth.paired()?;
    let mut rates = app
        .shown_rates
        .lock()
        .map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    rates.0.retain(|id, _| paired.contains(id));
    rates.allow(device, clock::now()).then_some(()).ok_or(BUSY)
}

fn live(elapsed: Duration) -> bool {
    elapsed < DEADLINE
}

pub(in crate::external::remote::http) async fn image(
    State(app): State<App>,
    session: Session,
    headers: HeaderMap,
    uri: Uri,
    Json(body): Json<ChatShown>,
) -> Result<Response, Response> {
    let start = Instant::now();
    checked_csrf(&session, &headers).await.map_err(refuse)?;
    let who = current(&app, &session).await.map_err(refuse)?;
    if uri.query().is_some() {
        return Err(refuse(Code::BAD_REQUEST));
    }
    admit(&app, who.0).map_err(rate_refusal)?;
    let selected = app.chat.selected(who, &body).map_err(refuse)?;
    let worker = app.clone();
    let request = body.clone();
    let job = app.shown.run(move || {
        let _guard = worker.converter.lock().map_err(|_| BUSY)?;
        load(&worker.auth.log, &selected, &request, start).map(|bytes| (selected, bytes))
    });
    let (selected, bytes) = tokio::time::timeout(DEADLINE.saturating_sub(start.elapsed()), job)
        .await
        .map_err(|_| refuse(BUSY))?
        .map_err(refuse)?
        .map_err(refuse)?;
    if current(&app, &session).await.map_err(refuse)? != who
        || !selected.matches(&app.chat.selected(who, &body).map_err(refuse)?)
    {
        return Err(refuse(STALE));
    }
    Ok(([("content-type", "image/jpeg")], bytes).into_response())
}

fn load(log: &Log, selected: &Selection, r: &ChatShown, start: Instant) -> Result<Vec<u8>, Code> {
    if !live(start.elapsed()) {
        return Err(BUSY);
    }
    let picture = selected.picture(r).ok_or(STALE)?;
    let bytes = fetch(log, &picture, r.large, start).ok_or(Code::NOT_FOUND)?;
    if !live(start.elapsed()) {
        return Err(BUSY);
    }
    if !selected.unchanged(r, &picture) {
        return Err(STALE);
    }
    Ok(bytes)
}

fn fetch(log: &Log, p: &Picture, large: bool, start: Instant) -> Option<Vec<u8>> {
    let dir = log.shown().ok();
    let limit = if large { LARGE } else { SMALL };
    if let Some(bytes) = dir
        .as_ref()
        .and_then(|d| cache::get(d, &p.key, large, limit))
    {
        return Some(bytes);
    }
    let copy = snapshot(&p.file, p.sent)?;
    let [small, big] = render(copy.path(), start)?;
    if let Some(dir) = dir {
        let _ = cache::save(&dir, &p.key, false, &small);
        let _ = cache::save(&dir, &p.key, true, &big);
    }
    Some(if large { big } else { small })
}

#[cfg(target_os = "macos")]
fn render(input: &std::path::Path, start: Instant) -> Option<[Vec<u8>; 2]> {
    use super::upload::preview::{View, convert};
    let dir = tempfile::tempdir().ok()?;
    let output = dir.path().join("picture.jpg");
    let make = |view| {
        convert(input, &output, view, start, &|| live(start.elapsed())).ok()??;
        let bytes = std::fs::read(&output).ok()?;
        cache::jpeg(&bytes).then_some(bytes)
    };
    Some([make(View::Small)?, make(View::Large)?])
}

#[cfg(not(target_os = "macos"))]
fn render(_: &std::path::Path, _: Instant) -> Option<[Vec<u8>; 2]> {
    None
}
