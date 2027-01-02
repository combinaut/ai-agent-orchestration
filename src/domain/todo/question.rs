use super::{answers::choices, item::strip_target};
use jiff::{civil::Date, tz::TimeZone};

pub(crate) struct Question<'a> {
    pub title: &'a str,
    pub why: &'a str,
    pub pick: usize,
    pub date: Option<Date>,
}

fn field<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    Some(body.split_once(key)?.1.split_once(']')?.0)
}

pub(crate) fn parse(text: &str) -> Option<Question<'_>> {
    let body = strip_target(text);
    let ask = body
        .strip_prefix("Ask: ")
        .or_else(|| body.strip_prefix("Merge: "))?;
    let (title, rest) = ask.split_once(" | Why: ")?;
    let (why, _) = rest.split_once(" [1: ")?;
    let options = choices(text);
    let pick = field(rest, "[pick: ")?.parse().ok()?;
    let date = field(rest, "[not before: ")
        .map(str::parse)
        .transpose()
        .ok()?;
    if !title.ends_with('?')
        || title.chars().count() > 160
        || why.is_empty()
        || why.chars().count() > 240
        || !(1..=4).contains(&options.len())
        || !(1..=options.len()).contains(&pick)
        || options.iter().any(|s| s.chars().count() > 96)
    {
        return None;
    }
    let expected = fields(why, &options, pick, date);
    if rest != expected || (body.starts_with("Merge: ") && !valid_merge(text, &options)) {
        return None;
    }
    Some(Question {
        title,
        why,
        pick,
        date,
    })
}

fn fields(why: &str, options: &[&str], pick: usize, date: Option<Date>) -> String {
    use std::fmt::Write;
    let mut expected = why.to_owned();
    for (i, label) in options.iter().enumerate() {
        let _ = write!(expected, " [{}: {label}]", i + 1);
    }
    let _ = write!(expected, " [pick: {pick}]");
    if let Some(d) = date {
        let _ = write!(expected, " [not before: {d}]");
    }
    expected
}

fn valid_merge(text: &str, options: &[&str]) -> bool {
    options == ["Yes", "Not now"]
        && super::target::parse(text).is_some_and(|l| l.endpoint.contains("/pulls/"))
}

pub(crate) fn later(text: &str) -> Option<f64> {
    if text.starts_with("Not asked again yet:") || text.contains("(parked, user said not now)") {
        return Some(f64::MAX);
    }
    let date = parse(text)?.date?;
    Some(
        date.at(0, 0, 0, 0)
            .to_zoned_datetime(TimeZone::system())
            .ok()?
            .timestamp()
            .as_duration()
            .as_secs_f64(),
    )
}

pub(crate) fn note(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.starts_with("(answered ") || lower.ends_with("nothing to ask.") {
        return true;
    }
    if text.contains('?') || text.contains("[1: ") {
        return false;
    }
    lower.starts_with("ask later:")
        || lower.starts_with("later one named merge")
        || lower.starts_with("nothing to ask")
        || lower.starts_with("no questions")
        || lower.starts_with("no action needed")
        || lower.starts_with("no user action")
        || lower.contains("raise again ")
        || lower.contains("merge ok given")
        || lower.contains("merge yes given")
        || lower.starts_with("answered:")
        || lower.starts_with("note:")
        || lower.starts_with("fyi:")
        || lower.starts_with("status:")
        || lower.ends_with(" merged.")
        || lower.ends_with(" is green.")
}

pub(super) fn request(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.starts_with("ask later:") {
        return false;
    }
    lower.contains('?')
        || lower.contains("[1: ")
        || lower.split(|c: char| !c.is_alphabetic()).any(|word| {
            matches!(
                word,
                "please"
                    | "need"
                    | "needs"
                    | "approve"
                    | "choose"
                    | "confirm"
                    | "decide"
                    | "your"
                    | "review"
                    | "allow"
                    | "should"
                    | "can"
            )
        })
}

pub(crate) fn malformed(text: &str) -> bool {
    (text.starts_with("Ask: ") || text.starts_with("Merge: ")) && parse(text).is_none()
}
