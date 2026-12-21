use super::{Bucket, author, bucket, ci, field, nodes};
use jiff::Timestamp;
use serde_json::Value;
fn age(raw: &str, now: Timestamp) -> String {
    let Ok(then) = raw.parse::<Timestamp>() else {
        return String::new();
    };
    let days = (now.as_second() - then.as_second()) / 86400;
    match days {
        ..=0 => "today".into(),
        1..14 => format!("{days}d"),
        14..60 => format!("{}w", days / 7),
        _ => format!("{}mo", days / 30),
    }
}
fn status(pr: &Value, now: Timestamp) -> String {
    let mut parts = vec![author(pr), age(field(pr, "updatedAt"), now)];
    match ci(pr).as_str() {
        Some("FAILURE" | "ERROR") => parts.push("CI failing".into()),
        Some("PENDING" | "EXPECTED") => parts.push("CI running".into()),
        _ => (),
    }
    let n = nodes(pr, "reviewThreads")
        .iter()
        .filter(|v| v["isResolved"] == false)
        .count();
    if pr["reviewThreads"]["pageInfo"]["hasNextPage"] == true {
        parts.push(format!("{n}+ threads (first 100 checked)"));
    } else if n != 0 {
        parts.push(format!("{n} thread{}", if n == 1 { "" } else { "s" }));
    }
    match field(pr, "mergeable") {
        "CONFLICTING" => parts.push("conflicts".into()),
        "UNKNOWN" => parts.push("merge state unknown".into()),
        _ => (),
    }
    parts.retain(|p| !p.is_empty());
    parts.join(" · ")
}
fn row(pr: &Value, now: Timestamp) -> String {
    let mut title = field(pr, "title").replace('|', "/");
    if title.chars().count() > 60 {
        title = format!("{}…", title.chars().take(59).collect::<String>().trim_end());
    }
    format!("| {} | {title} | {} |", field(pr, "url"), status(pr, now))
}
pub(crate) fn render(entries: &[Value], label: &str, actionable: bool, now: Timestamp) -> String {
    let total = entries.len();
    let ready = entries
        .iter()
        .filter(|pr| bucket(pr) == Bucket::Ready)
        .count();
    let mut out = vec![format!(
        "**{total} PRs requesting your review in {label}** — {ready} actionable, {total} total"
    )];
    for (kind, title) in [
        (Bucket::Ready, "🔔 Ready for your review"),
        (Bucket::Unknown, "❔ Merge state unknown"),
        (Bucket::Running, "⏳ Waiting on CI"),
        (Bucket::Failed, "🔴 CI failing"),
        (Bucket::Conflict, "🔴 Conflicting"),
        (Bucket::Draft, "📝 Drafts"),
    ] {
        if actionable && kind != Bucket::Ready {
            break;
        }
        let rows = entries
            .iter()
            .filter(|p| bucket(p) == kind)
            .map(|p| row(p, now))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        out.push(format!(
            "\n**{title} ({})**\n\n| PR | Title | Author · status |\n|---|---|---|",
            rows.len()
        ));
        out.extend(rows);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn age_uses_days_weeks_and_months() {
        for (day, expected) in [
            (0, "today"),
            (1, "1d"),
            (13, "13d"),
            (14, "2w"),
            (59, "8w"),
            (60, "2mo"),
        ] {
            let now = Timestamp::from_second(day * 86400).unwrap();
            assert_eq!(age("1970-01-01T00:00:00Z", now), expected);
        }
    }
    #[test]
    fn table_limits_titles_and_reports_unresolved_threads() {
        let now = Timestamp::UNIX_EPOCH;
        let mut pr = json!({"title":"é".repeat(60),"reviewThreads":{"nodes":[{"isResolved":true},{"isResolved":false}]}});
        assert_eq!(
            row(&pr, now),
            format!("|  | {} | unknown · 1 thread |", "é".repeat(60))
        );
        pr["title"] = json!("x".repeat(61));
        pr["reviewThreads"]["nodes"][0]["isResolved"] = json!(false);
        assert_eq!(
            row(&pr, now),
            format!("|  | {}… | unknown · 2 threads |", "x".repeat(59))
        );
        pr["reviewThreads"]["pageInfo"] = json!({"hasNextPage":true});
        assert!(status(&pr, now).contains("2+ threads"));
        pr["isDraft"] = json!(true);
        assert!(!render(std::slice::from_ref(&pr), "all", true, now).contains("Drafts"));
        assert!(render(&[pr], "all", false, now).contains("Drafts"));
    }
}
