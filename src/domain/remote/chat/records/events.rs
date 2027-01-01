use super::{ChatKind::Event, Record, Value};
use crate::domain::remote::chat::opaque;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy)]
enum Envelope {
    Task,
    Peer,
}

fn envelope(text: &str) -> Option<Envelope> {
    static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"(?i)<\s*/?\s*(task-notification|cross-session-message)").ok()
    });
    let tag = TAG.as_ref()?.captures(text)?;
    Some(if tag[1].eq_ignore_ascii_case("task-notification") {
        Envelope::Task
    } else {
        Envelope::Peer
    })
}

pub(in crate::domain::remote::chat) fn wrapped(text: &str) -> bool {
    envelope(text).is_some()
}

fn field<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{tag}"))?;
    if !rest.starts_with('>') && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let (_, inner) = rest.split_once('>')?;
    let (body, _) = inner.split_once(&format!("</{tag}>"))?;
    Some(body.trim()).filter(|s| !s.is_empty() && !wrapped(s))
}

fn peer(origin: &Value, text: &str) -> (String, String) {
    let name = origin["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !wrapped(s));
    let title = name.map_or_else(
        || "Message from another session".into(),
        |s| format!("Message from {s}"),
    );
    let body = origin["body"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| field(text, "cross-session-message"))
        .unwrap_or_default();
    (title, body.into())
}

fn task(text: &str) -> (String, String) {
    let inner = field_content(text).unwrap_or(text);
    let title = field(inner, "summary").unwrap_or("Task notification");
    let body = field(inner, "event")
        .or_else(|| field(inner, "result"))
        .unwrap_or_default();
    (title.into(), body.into())
}

fn field_content(text: &str) -> Option<&str> {
    let (_, rest) = text.split_once("<task-notification>")?;
    Some(rest.split_once("</task-notification>")?.0)
}

impl Record {
    pub(super) fn event(&mut self, origin: &Value, text: &str) -> bool {
        let source = match origin["kind"].as_str() {
            Some("peer") => Envelope::Peer,
            Some("task-notification") => Envelope::Task,
            _ => match envelope(text) {
                Some(e) => e,
                None => return false,
            },
        };
        let (title, body) = match source {
            Envelope::Peer => peer(origin, text),
            Envelope::Task => task(text),
        };
        let mut message = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if !body.is_empty() {
            message.push('\n');
            message.push_str(&body);
        }
        self.delivery = Some(opaque(&message));
        self.push(Event, &message, &Value::Null);
        true
    }
}
