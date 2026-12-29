use semver::Version;

pub(crate) const REPO: &str = "combinaut/ai-agent-orchestration";
const REPO_PREFIX: &str = "https://github.com/combinaut/ai-agent-orchestration/";

pub(crate) fn pr_url(raw: &str, expected_number: Option<&str>) -> Option<String> {
    let rest = raw.strip_prefix(REPO_PREFIX)?;
    let (kind, digits) = rest.split_once('/')?;
    if !matches!(kind, "pull" | "issues") || !is_digits(digits) {
        return None;
    }
    if expected_number.is_some_and(|want| want != digits) {
        return None;
    }
    Some(format!("{REPO_PREFIX}{kind}/{digits}"))
}

pub(crate) fn release_url(tag: &str) -> Option<String> {
    if !is_safe_tag(tag) {
        return None;
    }
    let version = tag.strip_prefix('v').unwrap_or(tag);
    Version::parse(version).ok()?;
    Some(format!("{REPO_PREFIX}releases/tag/{tag}"))
}

pub(crate) fn allowed_url(raw: &str) -> Option<String> {
    if let Some(url) = pr_url(raw, None) {
        return Some(url);
    }
    let tag = raw
        .strip_prefix(REPO_PREFIX)?
        .strip_prefix("releases/tag/")?;
    release_url(tag)
}

fn is_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

fn is_safe_tag(tag: &str) -> bool {
    !tag.is_empty()
        && !tag.contains("..")
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_repo_issue_pull_and_release_urls() {
        assert_eq!(
            pr_url(
                "https://github.com/combinaut/ai-agent-orchestration/issues/362",
                Some("362")
            )
            .as_deref(),
            Some("https://github.com/combinaut/ai-agent-orchestration/issues/362")
        );
        assert_eq!(
            allowed_url("https://github.com/combinaut/ai-agent-orchestration/pull/362").as_deref(),
            Some("https://github.com/combinaut/ai-agent-orchestration/pull/362")
        );
        assert_eq!(
            release_url("v1.5.1").as_deref(),
            Some("https://github.com/combinaut/ai-agent-orchestration/releases/tag/v1.5.1")
        );
        assert_eq!(
            allowed_url("https://github.com/combinaut/ai-agent-orchestration/releases/tag/v1.5.1")
                .as_deref(),
            Some("https://github.com/combinaut/ai-agent-orchestration/releases/tag/v1.5.1")
        );
    }

    #[test]
    fn rejects_foreign_non_https_and_malformed_urls() {
        let rejected = [
            "http://github.com/combinaut/ai-agent-orchestration/issues/362",
            "https://evil.example/combinaut/ai-agent-orchestration/issues/362",
            "https://github.com.evil.example/combinaut/ai-agent-orchestration/issues/362",
            "https://github.com@evil.example/combinaut/ai-agent-orchestration/issues/362",
            "https://github.com/other/ai-agent-orchestration/issues/362",
            "https://github.com/combinaut/other/issues/362",
            "https://github.com/combinaut/ai-agent-orchestration/issues/362?x=1",
            "https://github.com/combinaut/ai-agent-orchestration/issues/362#frag",
            "https://github.com/combinaut/ai-agent-orchestration/issues/362/../1",
            "https://github.com/combinaut/ai-agent-orchestration/commit/abcdef1",
            "https://github.com/combinaut/ai-agent-orchestration/releases/tag/../latest",
            "https://github.com/combinaut/ai-agent-orchestration/releases/tag/v1.5.1?a=1",
            "https://github.com/combinaut/ai-agent-orchestration/releases/tag/not-semver",
            "javascript:alert(1)",
            "file:///etc/passwd",
        ];
        for raw in rejected {
            assert_eq!(allowed_url(raw), None, "unexpectedly allowed {raw:?}");
        }
        assert_eq!(
            pr_url(
                "https://github.com/combinaut/ai-agent-orchestration/issues/362",
                Some("999")
            ),
            None
        );
        assert_eq!(release_url("v9.9.9\x1b[31m\x07"), None);
        assert_eq!(release_url("../latest"), None);
    }
}
