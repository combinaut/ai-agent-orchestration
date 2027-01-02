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
    if !body.starts_with("Merge: ") && MARKER.as_ref().ok()?.is_match(body) {
        return None;
    }
    let target = target.to_ascii_lowercase();
    let caps = LINK.as_ref().ok()?.captures(&target)?;
    let (repo, kind, id) = (&caps[1], &caps[2], &caps[3]);
    if body.starts_with("Merge: ") && (kind != "pull" || merge_number(body) != Some(id)) {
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

fn merge_number(body: &str) -> Option<&str> {
    let title = body.split_once(" | Why: ")?.0.strip_suffix('?')?;
    let number = title.split_whitespace().next_back()?;
    Some(number.strip_prefix('#').unwrap_or(number))
}
