use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Item {
    pub source: String,
    pub text: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub later: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Item {
    pub(crate) fn new(source: &str, text: String) -> Self {
        Self {
            id: format!("{source}\0{text}"),
            source: source.into(),
            text,
            later: false,
            extra: BTreeMap::new(),
        }
    }
}

pub(crate) type Scan = Option<BTreeMap<String, Source>>;

pub(crate) enum Source {
    Unreadable,
    Parked,
    Read(Vec<Item>),
}

impl Source {
    pub(crate) fn parse(name: &str, content: &str) -> Self {
        let Some(items) = Self::waits(content) else {
            return Self::Parked;
        };
        Self::Read(
            items
                .into_iter()
                .map(|text| Item::new(name, text))
                .collect(),
        )
    }

    pub(crate) fn waits(content: &str) -> Option<Vec<String>> {
        Self::inspect(content, |_| {})
    }

    pub(crate) fn inspect(content: &str, mut notify: impl FnMut(&str)) -> Option<Vec<String>> {
        let mut fenced = false;
        let mut parking = false;
        let mut waits = false;
        let mut section_seen = false;
        let mut items = Vec::new();
        for line in lines(content) {
            if line.trim_matches(space).starts_with("```") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            parking |= parked(line);
            let text = bullet(line, &mut waits);
            section_seen |= waits;
            let Some(text) = text else { continue };
            let note = super::question::note(&text);
            if note || super::question::malformed(&text) {
                notify(&text);
            }
            if !note {
                items.push(text);
            }
        }
        (!parking || section_seen).then_some(items)
    }
}

fn parked(line: &str) -> bool {
    let Some(id) = line
        .trim_end_matches([' ', '\t'])
        .strip_prefix("Paused: parked workspace=")
    else {
        return false;
    };
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn bullet(line: &str, waits: &mut bool) -> Option<String> {
    if line.starts_with('#') {
        *waits = line
            .trim_end_matches(space)
            .eq_ignore_ascii_case("## Waits on the user");
        return None;
    }
    if !*waits {
        return None;
    }
    let body = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| {
            line.split_once(". ")
                .filter(|(n, _)| n.parse::<u16>().is_ok())
                .map(|(_, body)| body)
        })
        .or_else(|| line.contains('?').then_some(line))?;
    let text = body
        .split(space)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty() && !empty_note(&text)).then_some(text)
}

fn empty_note(text: &str) -> bool {
    let marker = text
        .trim_matches(|c| " ()[]{}.,;:!…".contains(c))
        .to_ascii_lowercase();
    let (word, qualifier) = marker.split_once(' ').unwrap_or((&marker, ""));
    matches!(word, "none" | "nothing" | "n/a" | "-")
        && matches!(
            qualifier,
            "" | "now" | "yet" | "open" | "right now" | "at the moment" | "from the user"
        )
}

pub(super) fn space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

pub(super) fn lines(mut text: &str) -> impl Iterator<Item = &str> {
    let breaks = [
        '\n', '\r', '\x0b', '\x0c', '\x1c', '\x1d', '\x1e', '\u{85}', '\u{2028}', '\u{2029}',
    ];
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let Some((pos, sep)) = text.match_indices(breaks).next() else {
            return Some(std::mem::take(&mut text));
        };
        let line = &text[..pos];
        text = &text[pos + sep.len()..];
        if sep == "\r" {
            text = text.strip_prefix('\n').unwrap_or(text);
        }
        Some(line)
    })
}

#[cfg(test)]
mod tests;
