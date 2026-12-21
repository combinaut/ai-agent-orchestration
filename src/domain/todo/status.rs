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
    fn new(source: &str, text: String) -> Self {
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
        let mut fenced = false;
        let lines = content
            .lines()
            .filter(|line| {
                if line.trim().starts_with("```") {
                    fenced = !fenced;
                    return false;
                }
                !fenced
            })
            .collect::<Vec<_>>();
        if lines.iter().any(|line| parked(line)) {
            return Self::Parked;
        }
        let mut waits = false;
        let items = lines
            .into_iter()
            .filter_map(|line| bullet(line, &mut waits))
            .map(|text| Item::new(name, text))
            .collect();
        Self::Read(items)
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
        *waits = line.trim_end().eq_ignore_ascii_case("## Waits on the user");
        return None;
    }
    if !*waits {
        return None;
    }
    let body = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?;
    let text = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let marker = text
        .trim_matches(|c| " ()[]{}.,;:!".contains(c))
        .to_ascii_lowercase();
    let empty = matches!(
        marker.as_str(),
        "none" | "none yet" | "nothing" | "nothing yet" | "n/a" | "-"
    );
    (!text.is_empty() && !empty).then_some(text)
}
