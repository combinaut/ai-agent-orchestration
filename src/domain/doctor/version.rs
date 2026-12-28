use super::Finding;
use regex::Regex;
fn numbers(s: &str) -> Option<Vec<u64>> {
    s.split('.').map(|v| v.parse().ok()).collect()
}
pub(crate) fn compare(
    tool: &str,
    current: &str,
    latest: &str,
    command: Vec<String>,
) -> Option<Finding> {
    let preview = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]+").ok()?;
    let (installed, pending) =
        if tool == "herdr" && preview.find(latest).is_some_and(|s| s.as_str() == latest) {
            let Some(build) = preview.find(current) else {
                return Some(Finding::bad(
                    "Cannot verify the installed Herdr preview build.",
                ));
            };
            let old = build.as_str();
            (old, latest[..10] >= old[..10] && old != latest)
        } else {
            let re = Regex::new(r"(?:^|[^\w.])v?([0-9]+\.[0-9]+\.[0-9]+)(?:$|[^\w.-])").ok()?;
            let old = re.captures(current)?.get(1)?.as_str();
            let next = numbers(latest)?;
            if next.len() != 3 {
                return None;
            }
            (old, next > numbers(old)?)
        };
    if !pending {
        return Some(Finding::good(format!("{installed} is current.")));
    }
    Some(Finding {
        command,
        ..Finding::bad(format!("{installed} → {latest}."))
    })
}
#[test]
fn numeric_and_preview() {
    assert!(
        !compare("codex", "codex 1.9.0", "1.10.0", vec![])
            .unwrap()
            .ok
    );
    assert!(
        !compare("herdr", "2026-01-03-aaaa", "2026-01-03-bbbb", vec![])
            .unwrap()
            .ok
    );
    assert!(compare("codex", "1.9.0-beta", "1.10.0", vec![]).is_none());
}
