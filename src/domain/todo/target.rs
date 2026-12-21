use regex::Regex;
use std::sync::LazyLock;

pub(super) static LINK: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
    Regex::new(r"(?i-u)^(?:https?://)?(?:www\.)?github\.com/([\w.-]+/[\w.-]+/(?:pull|issues)/\d+)$")
});
pub(super) static MARKER: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"(?-u)\[\d+:"));

pub(super) fn link(text: &str) -> Option<String> {
    let (body, target) = text.rsplit_once(" -> ")?;
    if MARKER.as_ref().ok()?.is_match(body) {
        return None;
    }
    let path = LINK.as_ref().ok()?.captures(target.trim())?;
    Some(format!(
        "https://github.com/{}",
        path[1].to_ascii_lowercase()
    ))
}
