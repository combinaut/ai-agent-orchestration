use regex::Regex;
use std::sync::LazyLock;

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i-u)^(?:https?://)?(?:www\.)?github\.com/([\w.-]+/[\w.-]+/(?:pull|issues)/\d+)$")
        .unwrap_or_else(|e| panic!("{e}"))
});
static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)\[\d+:").unwrap_or_else(|e| panic!("{e}")));

pub(super) fn link(text: &str) -> Option<String> {
    let (body, target) = text.rsplit_once(" -> ")?;
    if MARKER.is_match(body) {
        return None;
    }
    let path = LINK.captures(target.trim())?;
    Some(format!(
        "https://github.com/{}",
        path[1].to_ascii_lowercase()
    ))
}
