use super::{BTreeMap, Error, Mode, Result, Value};
use crate::external::watch::roster::field;

type Facts = Vec<(String, String)>;
fn invalid() -> Error {
    Error::Invalid("incomplete PR snapshot".into())
}
fn nodes(v: &Value) -> Result<&[Value]> {
    if v["pageInfo"]["hasNextPage"] != false {
        return Err(invalid());
    }
    Ok(v["nodes"].as_array().ok_or_else(invalid)?)
}
pub(super) fn facts(pr: &Value, mode: Mode, bot: &str) -> Result<Facts> {
    let title = pr["title"].as_str().ok_or_else(invalid)?;
    let state = pr["state"].as_str().ok_or_else(invalid)?;
    let head = pr["headRefOid"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    if !matches!(state, "MERGED" | "CLOSED" | "OPEN")
        || !pr["number"].is_u64()
        || !pr["repository"]["nameWithOwner"].is_string()
    {
        return Err(invalid());
    }
    let threads = nodes(&pr["reviewThreads"])?
        .iter()
        .filter(|r| r["isResolved"] == false)
        .map(|r| field(r, "id"))
        .collect::<Vec<_>>();
    let reviews = nodes(&pr["latestReviews"])?;
    let rollup = pr["commits"]["nodes"][0]["commit"]
        .get("statusCheckRollup")
        .ok_or_else(invalid)?;
    if mode == Mode::Prs {
        return reviewer(pr, head, rollup, reviews, &threads);
    }
    let reviews = nodes(&pr["latestOpinionatedReviews"])?;
    if state != "OPEN" {
        return Ok(if state == "MERGED" {
            vec![("MERGED".into(), title.into())]
        } else {
            vec![]
        });
    }
    open(pr, mode, bot, &threads, reviews, rollup)
}
fn open(
    pr: &Value,
    mode: Mode,
    bot: &str,
    threads: &[String],
    reviews: &[Value],
    rollup: &Value,
) -> Result<Facts> {
    let title = pr["title"].as_str().ok_or_else(invalid)?;
    let mut out = vec![];
    let mut emit = |kind: &str, detail: &str| {
        let label = if detail.is_empty() {
            title.to_owned()
        } else {
            format!("{title} [{detail}]")
        };
        out.push((kind.to_owned(), label));
    };
    if !threads.is_empty() {
        emit("THREADS", &format!("{} unresolved", threads.len()));
    }
    checks(rollup, &mut emit)?;
    decision(pr, reviews, &mut emit);
    feedback(pr, bot, &mut emit);
    if mode == Mode::Pulls {
        out.retain(|(kind, _)| !matches!(kind.as_str(), "NOCHECKS" | "CONFLICT" | "NOREVIEWER"));
    }
    Ok(out)
}
fn checks(rollup: &Value, emit: &mut impl FnMut(&str, &str)) -> Result<()> {
    let mut by_name = BTreeMap::new();
    if rollup.is_null() {
        emit("NOCHECKS", "no checks on the current head");
        return Ok(());
    }
    for c in nodes(&rollup["contexts"])? {
        let name = c["name"]
            .as_str()
            .or_else(|| c["context"].as_str())
            .ok_or_else(invalid)?;
        let prior = by_name.entry(name).or_insert(c);
        if field(c, "startedAt") >= field(prior, "startedAt") {
            *prior = c;
        }
    }
    if by_name.is_empty() {
        emit("NOCHECKS", "no checks on the current head");
    }
    let red = by_name
        .into_iter()
        .filter(|(_, c)| {
            matches!(c["conclusion"].as_str(), Some("FAILURE" | "TIMED_OUT"))
                || matches!(c["state"].as_str(), Some("FAILURE" | "ERROR"))
        })
        .map(|(k, _)| k)
        .collect::<Vec<_>>();
    if !red.is_empty() {
        emit("RED", &red.join(","));
    }
    Ok(())
}
fn decision(pr: &Value, reviews: &[Value], emit: &mut impl FnMut(&str, &str)) {
    if pr["mergeable"] == "CONFLICTING" {
        emit(
            "CONFLICT",
            &format!("conflicts with {}", field(pr, "baseRefName")),
        );
    }
    if pr["reviewDecision"] == "CHANGES_REQUESTED" {
        emit("CHANGES", "");
        return;
    }
    if pr["reviewDecision"] != "APPROVED" {
        if pr["isDraft"] == false && pr["reviewRequests"]["totalCount"] == 0 {
            emit("NOREVIEWER", "");
        }
        return;
    }
    if !reviews
        .iter()
        .any(|r| r["state"] == "APPROVED" && r["commit"]["oid"] == pr["headRefOid"])
    {
        emit("APPROVED-OLDHEAD", "approval is not on the current head");
    } else if pr["baseRefName"] == pr["repository"]["defaultBranchRef"]["name"] {
        emit("APPROVED", "");
    } else {
        emit("APPROVED-STACKED", &stacked(pr));
    }
}
fn feedback(pr: &Value, bot: &str, emit: &mut impl FnMut(&str, &str)) {
    let Some(reviews) = pr["reviews"]["nodes"].as_array() else {
        return;
    };
    if let Some(review) = commented(pr, bot).last() {
        let name = review["author"]["login"].as_str().unwrap_or("unknown");
        emit("COMMENTED", &format!("by {name}"));
    }
    let Some(review) = reviews.iter().rev().find(|r| r["author"]["login"] == bot) else {
        return;
    };
    let body = field(review, "body");
    if let Some((_, detail)) = body.split_once("Needs a closer look") {
        emit(
            "COPILOT",
            detail.trim().lines().next().unwrap_or("see overview"),
        );
    }
}
pub(super) fn commented<'a>(pr: &'a Value, bot: &'a str) -> impl Iterator<Item = &'a Value> {
    pr["reviews"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |r| {
            let author = &r["author"];
            r["state"] == "COMMENTED"
                && r["body"].as_str().is_some_and(|b| !b.trim().is_empty())
                && r["comments"]["totalCount"].as_u64().unwrap_or_default() == 0
                && author["__typename"] != "Bot"
                && (!author["login"].is_string()
                    || (author["login"] != pr["author"]["login"] && author["login"] != bot))
        })
}
fn stacked(pr: &Value) -> String {
    let base = format!("base {}", field(pr, "baseRefName"));
    let Some(gates) = pr["gates"].as_array().filter(|a| !a.is_empty()) else {
        return base;
    };
    let contexts = &pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"];
    let ran = contexts
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| gates.contains(&c["name"]) || gates.contains(&c["context"]));
    format!("{base}, full CI {}", if ran { "ran" } else { "not run" })
}
mod reviewer;
use reviewer::reviewer;
