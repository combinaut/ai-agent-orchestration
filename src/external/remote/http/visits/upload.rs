#[cfg(target_os = "macos")]
pub(super) mod preview;
mod receive;
#[cfg(test)]
mod tests;

use super::{App, Session, chat::current, message::refuse};
use crate::{
    domain::remote::{
        DeviceId,
        message::{MIB, valid_id},
    },
    external::remote::{
        clock,
        http::checked_csrf,
        log::uploads::{Key, Operation, Start, Transfer},
        stream::StreamFlag,
    },
};
use axum::{
    Json,
    body::Body,
    extract::{Extension, State},
    http::{HeaderMap, StatusCode as Code},
    response::{IntoResponse, Response},
};
use std::time::Duration;
use tower_sessions::session::Id;

const BAD: Code = Code::UNPROCESSABLE_ENTITY;
const BUSY: Code = Code::SERVICE_UNAVAILABLE;

fn field<'a>(headers: &'a HeaderMap, key: &str) -> Result<&'a str, Code> {
    let mut values = headers.get_all(key).iter();
    let value = values.next().ok_or(BAD)?.to_str().map_err(|_| BAD)?;
    if values.next().is_some() {
        return Err(BAD);
    }
    Ok(value)
}

fn parse(headers: &HeaderMap, device: DeviceId) -> Result<(Key, Operation), Code> {
    let draft = field(headers, "x-message-id")?;
    let item = field(headers, "x-file-id")?;
    if !valid_id(draft) || !valid_id(item) {
        return Err(BAD);
    }
    let op = if headers.contains_key("x-operation") {
        field(headers, "x-operation")?
    } else {
        "upload"
    };
    let operation = match op {
        "upload" => metadata(headers)?,
        "check" => Operation::Check,
        "cancel" => Operation::Cancel,
        _ => return Err(BAD),
    };
    Ok((
        Key {
            device,
            draft: draft.into(),
            item: item.into(),
        },
        operation,
    ))
}

fn safe_name_char(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '/' | '\\' | '\u{061c}' | '\u{200e}'..='\u{200f}' |
        '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn metadata(headers: &HeaderMap) -> Result<Operation, Code> {
    let size = field(headers, "x-file-size")?;
    if !size.bytes().all(|c| c.is_ascii_digit()) {
        return Err(BAD);
    }
    let size = size.parse::<u64>().map_err(|_| BAD)?;
    if size > 512 * MIB {
        return Err(Code::PAYLOAD_TOO_LARGE);
    }
    if size == 0 {
        return Err(BAD);
    }
    let raw = field(headers, "x-file-name")?;
    if raw
        .split('%')
        .skip(1)
        .any(|v| v.len() < 2 || !v.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit))
    {
        return Err(BAD);
    }
    let name = percent_encoding::percent_decode_str(raw)
        .decode_utf8()
        .map_err(|_| BAD)?;
    let mut name: String = name.chars().filter(|&c| safe_name_char(c)).collect();
    if name.len() > 128 {
        let end = crate::domain::remote::message::extension(&name).map_or(0, |s| s.len() + 1);
        name.replace_range(name.floor_char_boundary(128 - end)..name.len() - end, "");
    }
    if name.trim().is_empty() {
        return Err(BAD);
    }
    Ok(Operation::Upload(name, size))
}

pub(in crate::external::remote::http) async fn handle(
    State(app): State<App>,
    flag: Option<Extension<StreamFlag>>,
    session: Session,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, Response> {
    checked_csrf(&session, &headers).await.map_err(refuse)?;
    let (device, id) = current(&app, &session).await.map_err(refuse)?;
    let (key, op) = parse(&headers, device).map_err(refuse)?;
    let upload = matches!(op, Operation::Upload(..));
    super::message::admit_upload(&app, device, upload).map_err(super::message::rate_refusal)?;
    if !upload {
        receive::empty_body_size(&body).map_err(refuse)?;
    }
    let item = key.item.clone();
    let start = admit(&app, key, op).await?;
    let size = match start {
        Start::Ready(size) => size,
        Start::Cancelling(signal) => {
            tokio::time::timeout(Duration::from_secs(1), signal.closed())
                .await
                .map_err(|_| refuse(Code::TOO_MANY_REQUESTS))?;
            return Ok(Code::NO_CONTENT.into_response());
        }
        Start::Cancelled => return Ok(Code::NO_CONTENT.into_response()),
        Start::Write(file) => {
            if let Some(Extension(flag)) = flag {
                flag.upload();
            }
            receive::run(app.clone(), id, device, body, file)
                .await
                .map_err(refuse)?
        }
    };
    current(&app, &session).await.map_err(refuse)?;
    Ok(Json(serde_json::json!({"id":item,"size":size})).into_response())
}

async fn admit(app: &App, key: Key, op: Operation) -> Result<Start, Response> {
    let log = app.auth.log.clone();
    app.jobs
        .run_soon(move || log.start(key, op))
        .await
        .map_err(|_| refuse(BUSY))?
        .map_err(refuse)
}
