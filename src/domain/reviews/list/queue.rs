use super::{Bucket, author, bucket, field, hash, ledger, mine, nodes, previous, repo, requested};
use jiff::Timestamp;
use serde_json::{Value, json};
pub(crate) const OFF: &str =
    "codex is off in providers.enabled (ORCH_PROVIDERS); Codex reviews are not dispatched";
pub(crate) fn agent(repo: &str, number: u64, sha: &str, round: &str) -> String {
    let suffix = if round.is_empty() {
        String::new()
    } else {
        format!("-{}", &hash(round)[..4])
    };
    let short = sha.chars().take(7).collect::<String>();
    format!(
        "rev{number}-{short}-{}{suffix}",
        &hash(&repo.to_lowercase())[..6]
    )
    .chars()
    .take(32)
    .collect()
}
fn again(pr: &Value, me: &str, at: &str) -> bool {
    if !requested(pr, me) {
        return false;
    }
    nodes(pr, "timelineItems")
        .iter()
        .filter(|v| mine(v, me))
        .any(|v| {
            match (
                field(v, "createdAt").parse::<Timestamp>(),
                at.parse::<Timestamp>(),
            ) {
                (Ok(request), Ok(done)) => request > done,
                _ => true,
            }
        })
}
fn entry(pr: &Value, kind: &str, at: &str, model: &str) -> Value {
    let sha = field(pr, "headRefOid");
    let round = if kind == "re-request" { at } else { "" };
    let name = agent(
        repo(pr),
        pr["number"].as_u64().unwrap_or_default(),
        sha,
        round,
    );
    json!({"url":pr["url"],"number":pr["number"],"title":pr["title"],"author":author(pr),"repo":repo(pr),"sha":sha,"kind":kind,"agent":name,"model":model})
}
#[derive(Default)]
pub(crate) struct Queue {
    pub entries: Vec<Value>,
    pub blocked: Vec<Value>,
    pub stuck: Vec<Value>,
    pub skipped: usize,
}
impl Queue {
    pub(crate) fn add(
        &mut self,
        pr: &Value,
        ledger: &Value,
        me: &str,
        model: &str,
        now: Timestamp,
    ) {
        let url = field(pr, "url");
        let sha = field(pr, "headRefOid");
        let known = ledger::heads(&ledger[url]);
        let record = known.get(sha).unwrap_or(&Value::Null);
        let state = field(record, "state");
        let at = field(record, "at");
        let minutes = at
            .parse::<Timestamp>()
            .map_or(0, |t| (now.as_second() - t.as_second()) / 60);
        if state == "pending" && minutes >= 30 {
            self.stuck.push(json!({"url":url,"sha":sha,"agent":record["agent"],"pane":record["pane"],"minutes":minutes}));
        }
        if state == "blocked" {
            self.blocked.push(json!({"url":url,"sha":sha,"reason":record["reason"].as_str().unwrap_or("unknown")}));
        }
        if bucket(pr) != Bucket::Ready {
            return;
        }
        let kind = match state {
            "done" if again(pr, me, at) => "re-request",
            _ if !record.is_null() && state != "retry" => {
                self.skipped += 1;
                return;
            }
            _ if !known.is_empty() || !previous(pr).is_empty() => "re-review",
            _ => "review",
        };
        self.entries.push(entry(pr, kind, at, model));
    }
}
#[test]
fn request_must_be_personal_and_newer() {
    let mut pr = json!({"reviewRequests":{"nodes":[{"requestedReviewer":{"slug":"team"}}]},"timelineItems":{"nodes":[{"requestedReviewer":{"login":"Me"},"createdAt":"2026-12-21T00:00:00Z"}]}});
    assert!(!again(&pr, "me", "2026-12-19T00:00:00Z"));
    pr["reviewRequests"]["nodes"][0]["requestedReviewer"] = json!({"login":"me"});
    assert!(again(&pr, "me", "2026-12-19T00:00:00Z"));
    assert!(!again(&pr, "me", "2026-12-22T00:00:00Z"));
}
