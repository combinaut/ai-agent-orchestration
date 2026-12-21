use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct State {
    #[serde(default)]
    pub(crate) before: serde_json::Value,
    pub(crate) active: BTreeMap<String, String>,
    pub(crate) since: BTreeMap<String, i64>,
    pub(crate) seq: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Alert {
    pub(crate) text: String,
    pub(crate) owner: Option<String>,
    pub(crate) reason: String,
}
impl Alert {
    pub(crate) fn clear(text: &str) -> Self {
        Self {
            reason: "clear".into(),
            ..Self::start(text)
        }
    }
    pub(crate) fn start(text: &str) -> Self {
        Self {
            text: text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(4096)
                .collect(),
            owner: None,
            reason: "start".into(),
        }
    }
    pub(crate) fn line(&self, mode: &str, at: i64) -> String {
        let stamp = jiff::Timestamp::from_second(at)
            .unwrap_or_default()
            .to_zoned_datetime(jiff::tz::TimeZone::system());
        let stamp = stamp.strftime("%FT%T%z");
        let text = feed_text(mode, &self.text);
        format!("{stamp} {mode}: {text} ({})", self.reason)
    }
}
pub(super) fn changes(
    old: &State,
    active: BTreeMap<String, String>,
    _now: i64,
) -> (State, Vec<Alert>) {
    let alerts = active
        .iter()
        .filter(|(key, value)| old.active.get(*key) != Some(*value))
        .map(|(_, text)| Alert::start(text))
        .collect();
    (
        State {
            active,
            ..old.clone()
        },
        alerts,
    )
}

fn feed_text(mode: &str, text: &str) -> String {
    if mode == "hog"
        && let Some(hit) = hog_summary(text)
    {
        return hit;
    }
    if mode == "balance"
        && let Some((value, _)) = text
            .strip_prefix("BALANCE LOAD5(")
            .and_then(|s| s.split_once(')'))
    {
        return format!("BALANCE LOAD5 {value}");
    }
    text.into()
}
fn hog_summary(text: &str) -> Option<String> {
    let (kind, line) = text.split_once(" pid=")?;
    let (pid, detail) = line.split_once(' ')?;
    let comm = detail.split_once("comm=[")?.1.split_once(']')?.0;
    let prefix = if kind == "GITLONG" { "age=" } else { "rss=" };
    let shown = detail
        .split_ascii_whitespace()
        .find_map(|s| s.strip_prefix(prefix))?;
    Some(format!("{kind} {pid}/{comm} {shown}"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hog_feed_excludes_command() {
        let a = Alert::start("GITBIG pid=42 rss=2.3GB age=30s comm=[git] cmd=[git fetch]");
        assert_eq!(
            a.line("hog", 0).split_once(' ').unwrap().1,
            "hog: GITBIG 42/git 2.3GB (start)"
        );
    }
}
