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
