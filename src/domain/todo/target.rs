use regex::Regex;
use std::sync::LazyLock;

pub(super) static LINK: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
    Regex::new(r"(?-u)^(?:https?://)?(?:www\.)?github\.com/([\w.-]+/[\w.-]+)/(pull|issues)/(\d+)$")
});
pub(super) static MARKER: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"\[\d+:"));

#[derive(Clone)]
pub(crate) struct Link {
    pub(crate) url: String,
    pub(crate) endpoint: String,
}
pub(crate) fn parse(text: &str) -> Option<Link> {
    let (body, target) = text.rsplit_once(" -> ")?;
    let numbered = MARKER.as_ref().ok()?.is_match(body);
    if numbered && !merge(body) {
        return None;
    }
    let target = target.to_ascii_lowercase();
    let caps = LINK.as_ref().ok()?.captures(&target)?;
    let (repo, kind, id) = (&caps[1], &caps[2], &caps[3]);
    if (body.starts_with("Merge: ") || numbered)
        && (kind != "pull" || title(body).map(|(_, name, n)| (name, n)) != Some((repo, id)))
    {
        return None;
    }
    if repo.split('/').any(|s| matches!(s, "." | "..")) {
        return None;
    }
    let api = if kind == "pull" { "pulls" } else { "issues" };
    Some(Link {
        url: format!("https://github.com/{repo}/{kind}/{id}"),
        endpoint: format!("repos/{repo}/{api}/{id}"),
    })
}

pub(crate) fn link(text: &str) -> Option<String> {
    Some(parse(text)?.url)
}

fn request(text: &str) -> Option<regex::Captures<'_>> {
    static REQUEST: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:(?:Ask: |Merge: )?(?:(?:Can|May|Shall|Should) (?:I|we) (not )?)?Merge |Merge: )",
        )
    });
    REQUEST.as_ref().ok()?.captures(text)
}

pub(super) fn merge(text: &str) -> bool {
    request(text).is_some_and(|caps| caps.get(1).is_none())
}

pub(super) fn negated(text: &str) -> bool {
    request(text).is_some_and(|caps| caps.get(1).is_some())
}

fn title(body: &str) -> Option<(&str, &str, &str)> {
    static TITLE: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:PR )?(?-u:(?:([\w.-]+(?:/[\w.-]+)?)(?: #?|#)|#?)(\d+))\??$")
    });
    let title = body.split(" | Why: ").next()?.split(" [").next()?;
    let prefix = request(title)?.get(0)?.as_str();
    let caps = TITLE.as_ref().ok()?.captures(&title[prefix.len()..])?;
    Some((
        prefix,
        caps.get(1).map_or("", |s| s.as_str()),
        caps.get(2)?.as_str(),
    ))
}

pub(super) fn qualify(text: &str, open: &std::collections::BTreeSet<String>) -> Option<String> {
    if !merge(text) {
        return None;
    }
    let (body, target) = text.rsplit_once(" -> ")?;
    let (prefix, short, number) = title(body)?;
    let url = target.to_ascii_lowercase();
    let caps = LINK.as_ref().ok()?.captures(&url)?;
    let repo = &caps[1];
    if &caps[2] != "pull"
        || &caps[3] != number
        || !open.contains(&format!("https://github.com/{repo}/pull/{number}"))
    {
        return None;
    }
    if !short.is_empty() && !repo.split_once('/')?.1.eq_ignore_ascii_case(short) {
        return None;
    }
    let end = body.find(" | Why: ").or_else(|| body.find(" ["))?;
    Some(format!("{prefix}{repo} {number}?{}", &text[end..]))
}
