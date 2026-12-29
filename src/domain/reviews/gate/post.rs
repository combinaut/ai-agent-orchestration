use super::field;
use serde_json::{Value, json};
pub(crate) const TRAILER: &str = "*(Generated using Codex)*";
pub(crate) fn payload(data: &Value, head: &str, event: &str) -> Option<Value> {
    if !data
        .as_object()?
        .keys()
        .all(|s| matches!(s.as_str(), "body" | "comments"))
    {
        return None;
    }
    let comments = data.get("comments").cloned().unwrap_or_else(|| json!([]));
    comments.as_array()?;
    Some(json!({"body":data["body"].as_str()?,"comments":comments,"commit_id":head,"event":event}))
}
pub(crate) fn cite(review: &mut Value, id: Option<&str>) -> Result<bool, String> {
    let body = field(review, "body");
    let current = super::disputes::citation(body)?;
    let Some(id) = id else {
        return Ok(current.is_some());
    };
    if !crate::domain::reviews::record::lower_hex(id, 64) {
        return Err("--sweep-record needs a 64-digit lowercase hex id".into());
    }
    if current.is_none() {
        let body = body.trim_end().trim_end_matches(TRAILER).trim_end();
        review["body"] = json!(format!("{body}\n\nSweep record: {id}"));
        if super::disputes::citation(field(review, "body"))?.is_none() {
            return Err(
                "an unclosed HTML comment or code fence hides the Sweep record line".into(),
            );
        }
    } else if current.as_deref() != Some(id) {
        return Err("the review names a different sweep record".into());
    }
    Ok(true)
}
pub(crate) fn sign(data: &mut Value, kind: &str) {
    let body = field(data, "body").trim_end();
    let text = match kind {
        "codex" => format!(
            "{}\n\nSent by Codex\n\n{TRAILER}",
            body.trim_end_matches(TRAILER).trim_end()
        ),
        "claude" => format!("{body}\n\nSent by Claude"),
        "agy" => format!("{body}\n\nSent by Gemini"),
        _ => return,
    };
    data["body"] = json!(text);
    if kind == "codex" {
        for item in data["comments"].as_array_mut().into_iter().flatten() {
            sign_inline(item);
        }
    }
}
fn sign_inline(item: &mut Value) {
    if let Some(body) = item["body"].as_str() {
        item["body"] = json!(format!(
            "{}\n\n{TRAILER}",
            body.trim_end().trim_end_matches(TRAILER).trim_end()
        ));
    }
}
fn reason(s: &str) -> bool {
    matches!(
        s.strip_suffix('.')
            .unwrap_or(s)
            .to_ascii_lowercase()
            .as_str(),
        "cannot approve your own pull request"
            | "can not approve your own pull request"
            | "can't approve your own pull request"
    )
}
pub(crate) fn fallback(stderr: &str, stdout: &[u8]) -> bool {
    let mut diagnostics = stderr
        .lines()
        .filter_map(|v| {
            v.strip_prefix("gh: ")?
                .trim_end()
                .strip_suffix(" (HTTP 422)")
        })
        .peekable();
    if diagnostics.peek().is_none() {
        return false;
    }
    if diagnostics.any(reason) {
        return true;
    }
    let Ok(data) = serde_json::from_slice::<Value>(stdout) else {
        return false;
    };
    data["errors"].as_array().into_iter().flatten().any(|v| {
        let s = v
            .as_str()
            .unwrap_or_else(|| field(v, "message"))
            .to_ascii_lowercase();
        reason(s.strip_prefix("review ").unwrap_or(&s))
    })
}
#[test]
fn fallback_requires_confirmed_422() {
    let reply = br#"{"errors":[{"message":"Review cannot approve your own pull request."}]}"#;
    assert!(!fallback("gh: validation failed (HTTP 502)", reply));
    assert!(fallback("gh: validation failed (HTTP 422)", reply));
    assert!(!fallback("gh: unrelated (HTTP 422)", b"{}"));
}
