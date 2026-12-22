use regex::Regex;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

pub(super) static CHOICE: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"\[([0-9]+): ([^\[\]\r\n]+)\]"));

/// Consecutive numbered labels in the wait, excluding its jump target.
#[must_use]
pub fn choices(text: &str) -> Vec<&str> {
    let body = text.rsplit_once(" -> ").map_or(text, |(body, _)| body);
    let Ok(choice) = CHOICE.as_ref() else {
        return Vec::new();
    };
    choice
        .captures_iter(body)
        .enumerate()
        .map(|(index, capture)| {
            let label = capture.get(2)?.as_str().trim();
            (index < 9 && capture[1] == (index + 1).to_string() && valid(label)).then_some(label)
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

pub(super) const MAX_ANSWER_CHARS: usize = 512;

fn valid(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= MAX_ANSWER_CHARS
}

/// Question Markdown with terminal control characters stripped.
#[must_use]
pub fn question_text(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// The line for a digit in a question's answer file.
#[must_use]
pub fn digit_answer(raw: &str, digit: char) -> Option<String> {
    if !('1'..='9').contains(&digit) {
        return None;
    }
    let clean = question_text(raw);
    let mut lines = clean.lines();
    if !lines.any(|s| s.trim() == "## Options") {
        return Some(format!("{digit}\n"));
    }
    let prefix = format!("{digit}. ");
    let label = lines
        .take_while(|s| !s.trim().starts_with('#'))
        .filter_map(|line| line.strip_prefix(&prefix))
        .last()?;
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(format!("{digit} \"{label}\"\n"))
}

/// A panel item captured at render time.
#[derive(Deserialize)]
pub struct Decision {
    owner: String,
    text: String,
    generation: Option<serde_json::Number>,
}

/// Submitted answers keyed to the panel manifest.
#[derive(Deserialize)]
pub struct Submission {
    answers: Vec<serde_json::Value>,
}

/// Result of checking a panel entry against current generations.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer<'a> {
    /// Entry lacks a valid id.
    InvalidId,
    /// Entry failed validation.
    Failed(&'a str, &'static str),
    /// Entry identifies a live decision and a valid answer.
    Ready(&'a str, &'a str, &'a str),
}

impl Submission {
    /// Checks each answer against the rendered manifest and current first-seen timestamps.
    pub fn check<'a>(
        &'a self,
        manifest: &'a BTreeMap<String, Decision>,
        seen: &'a BTreeMap<String, serde_json::Number>,
    ) -> impl Iterator<Item = Answer<'a>> {
        self.answers
            .iter()
            .map(move |entry| check_entry(entry, manifest, seen))
    }
}

fn check_entry<'a>(
    entry: &'a serde_json::Value,
    manifest: &BTreeMap<String, Decision>,
    seen: &BTreeMap<String, serde_json::Number>,
) -> Answer<'a> {
    let Some(id) = entry["id"]
        .as_str()
        .filter(|s| (1..=64).contains(&s.chars().count()))
    else {
        return Answer::InvalidId;
    };
    let Some(key) = entry["key"].as_str() else {
        return Answer::Failed(id, "unknown item");
    };
    let Some(item) = manifest.get(key).filter(|d| {
        !d.generation
            .as_ref()
            .is_some_and(serde_json::Number::is_f64)
    }) else {
        return Answer::Failed(id, "unknown item");
    };
    let Some(answer) = entry["answer"].as_str().filter(|s| valid(s)) else {
        return Answer::Failed(id, "answer must contain 1-512 characters");
    };
    let options = choices(&item.text);
    if !options.is_empty() && !options.contains(&answer) {
        return Answer::Failed(id, "answer is not one of the choices");
    }
    let identifier = format!("{}.md\0{}", item.owner, item.text);
    if item.generation.is_none() || item.generation.as_ref() != seen.get(&identifier) {
        return Answer::Failed(id, "stale answer: item changed; refresh and answer again");
    }
    Answer::Ready(id, key, answer)
}
