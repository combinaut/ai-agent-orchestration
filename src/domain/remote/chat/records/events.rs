use super::{ChatKind::Event, Record, Value};
use crate::domain::remote::chat::opaque;
use regex::Regex;
use std::{borrow::Cow, sync::LazyLock};

#[derive(Clone, Copy)]
enum Envelope {
    Task,
    Peer,
}

fn envelope(text: &str) -> Option<Envelope> {
    let text = text.trim();
    let (tag, rest) = text.strip_prefix('<')?.split_once('>')?;
    let name = tag.split(char::is_whitespace).next()?;
    let kind = match name {
        "task-notification" => Envelope::Task,
        "cross-session-message" => Envelope::Peer,
        _ => return None,
    };
    let (_, tail) = rest.split_once(&format!("</{name}>"))?;
    tail.is_empty().then_some(kind)
}

pub(super) fn pasted_words(text: &str) -> Cow<'_, str> {
    static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?ms)^<pasted_content id="[^"\n<>]+">\n(.*?)\n</pasted_content id="[^"\n<>]+">$"#,
            r"|<pasted_content(?:\s[^<>]*)?>(.*?)</pasted_content>",
        ))
        .ok()
    });
    TAG.as_ref()
        .map_or(Cow::Borrowed(text), |re| re.replace_all(text, "$1$2"))
}

fn artifact_words(text: &str) -> Cow<'_, str> {
    static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"(?ms)^<artifact-content-authored-by-others/>(?:\n|$)|<artifact-content(?:\s[^<>]*)?>(.*?)</artifact-content>").ok()
    });
    TAG.as_ref()
        .map_or(Cow::Borrowed(text), |re| re.replace_all(text, "$1"))
}

fn field<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{tag}"))?;
    if !rest.starts_with('>') && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let (_, inner) = rest.split_once('>')?;
    let (body, _) = inner.split_once(&format!("</{tag}>"))?;
    Some(body.trim()).filter(|s| !s.is_empty())
}

pub(super) fn artifact_body(text: &str) -> &str {
    text.strip_prefix("<artifact-content-authored-by-others/>\n")
        .unwrap_or(text)
}

fn plain_peer(text: &str) -> &str {
    if let Some((header, rest)) = text.split_once(":\n")
        && (header == "A message from another session"
            || (header.contains("session") && header.ends_with("sent a message")))
        && let Some((body, advice)) = rest.rsplit_once("\n\n")
        && advice.contains("message")
    {
        return body.trim();
    }
    text
}

fn peer(origin: &Value, text: &str) -> (String, String) {
    let name = origin["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let title = name.map_or_else(
        || "Message from another session".into(),
        |s| format!("Message from {s}"),
    );
    let body = origin["body"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| field(text, "cross-session-message"))
        .unwrap_or_else(|| match envelope(text) {
            Some(Envelope::Peer) => "",
            _ => plain_peer(text),
        });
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
            message.push_str(&artifact_words(&body));
        }
        self.delivery = Some(opaque(&message));
        self.push(Event, &message, &Value::Null);
        true
    }
}
