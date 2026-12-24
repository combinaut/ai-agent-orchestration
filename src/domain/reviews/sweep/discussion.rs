use crate::domain::reviews::{
    Record,
    gate::{disputes, evidence::comment, field},
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
pub(crate) type Claims = HashMap<(String, String), String>;
pub(crate) fn claim(v: &Value) -> (String, String) {
    (
        field(v, "file").into(),
        field(v, "summary")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    )
}
fn collaborator(v: &Value) -> bool {
    matches!(
        field(v, "author_association"),
        "OWNER" | "MEMBER" | "COLLABORATOR"
    )
}
fn trusted(v: &Value, pr: &Value) -> bool {
    collaborator(v)
        || (!field(&v["user"], "login").is_empty() && v["user"]["login"] == pr["user"]["login"])
}
fn approval(v: &Value) -> bool {
    collaborator(v)
        && (v["state"] == "APPROVED"
            || v["state"] == "COMMENTED"
                && field(v, "body").lines().next() == Some("Verdict: APPROVE"))
}
type Disputes = HashSet<(u64, String, String)>;
pub(crate) fn claims(url: &str, pr: &Value, comments: &[Value], reviews: &[Value]) -> Claims {
    let disputes = reviews
        .iter()
        .filter(|r| approval(r))
        .flat_map(|r| {
            disputes::parse(field(r, "body"))
                .into_iter()
                .map(move |(id, key)| (id, key, field(r, "commit_id").to_owned()))
        })
        .collect::<Disputes>();
    let mut result = Claims::new();
    for c in comments.iter().filter(|c| trusted(c, pr)) {
        let Some(record) = comment(field(c, "body")) else {
            continue;
        };
        if record["pr"] != url || Record::parse(&record.to_string()).is_err() {
            continue;
        }
        let Some(cid) = c["id"].as_u64() else {
            continue;
        };
        carry(&mut result, &record, cid, &disputes);
    }
    result
}
fn carry(result: &mut Claims, record: &Value, cid: u64, disputes: &Disputes) {
    for item in record["items"].as_array().into_iter().flatten() {
        let id = field(item, "id");
        if item["class"] == "fix"
            && item["dispute"].is_null()
            && disputes.contains(&(cid, id.into(), field(record, "head").into()))
        {
            result.insert(claim(item), format!("{cid}/{id}"));
        }
    }
}
pub(crate) fn context(
    pr: &Value,
    comments: &[Value],
    threads: &[Value],
    reviews: &[Value],
) -> String {
    let mut parts = vec![format!(
        "Title: {}\nBody:\n{}",
        field(pr, "title"),
        field(pr, "body")
    )];
    comments_text(pr, comments, &mut parts);
    parts.extend(
        threads
            .iter()
            .rev()
            .take(50)
            .rev()
            .map(|v| message("Review thread comment", v)),
    );
    let mut reviews = reviews
        .iter()
        .rev()
        .filter(|v| !field(v, "body").is_empty())
        .take(50)
        .collect::<Vec<_>>();
    reviews.reverse();
    parts.extend(reviews.into_iter().map(|v| message("Review", v)));
    parts.join("\n\n")
}
fn comments_text(pr: &Value, comments: &[Value], parts: &mut Vec<String>) {
    let mut previous = super::history::History::default();
    let mut other = vec![];
    for c in comments.iter().rev() {
        let record = trusted(c, pr).then(|| comment(field(c, "body"))).flatten();
        if record.is_some_and(|v| previous.add(field(&c["user"], "login"), v)) {
            continue;
        }
        if other.len() < 50 {
            other.push(c);
        }
    }
    if let Some(history) = previous.render() {
        parts.push(format!(
            "Earlier sweep outcomes and their verdicts, by comment author:\n{history}"
        ));
    }
    other.reverse();
    parts.extend(other.into_iter().map(|v| message("Comment", v)));
}
fn message(label: &str, v: &Value) -> String {
    let who = field(&v["user"], "login");
    let body = field(v, "body").chars().take(4000).collect::<String>();
    let path = field(v, "path");
    let state = field(v, "state");
    let location = if path.is_empty() {
        String::new()
    } else {
        format!(" on {path}:{}", v["line"])
    };
    let status = if label == "Review" && !state.is_empty() {
        format!(" ({state})")
    } else {
        String::new()
    };
    format!("{label} by {who}{location}{status}:\n{body}")
}
