use regex::Regex;
use std::sync::LazyLock;

pub(crate) static CHOICE: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"\[([0-9]+): ([^\[\]\r\n]+)\]"));

/// Consecutive numbered labels in the wait, excluding its jump target.
#[must_use]
pub fn choices(text: &str) -> Vec<&str> {
    if super::target::merge(text) && super::target::parse(text).is_none() {
        return Vec::new();
    }
    let body = text.rsplit_once(" -> ").map_or(text, |(body, _)| body);
    let Ok(choice) = CHOICE.as_ref() else {
        return Vec::new();
    };
    let labels = choice
        .captures_iter(body)
        .enumerate()
        .map(|(index, capture)| {
            let label = capture.get(2)?.as_str().trim();
            (index < 9 && capture[1] == (index + 1).to_string() && valid(label)).then_some(label)
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    if (labels == ["Yes", "Not now"] || labels == ["Yes", "No"]) && super::target::negated(text) {
        return Vec::new();
    }
    labels
}

pub(super) const MAX_ANSWER_CHARS: usize = 512;

fn valid(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= MAX_ANSWER_CHARS
}
