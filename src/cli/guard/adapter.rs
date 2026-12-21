use super::{ERROR, log, reply};
use crate::domain::guard::Facts;
use serde_json::{Value, json};
use std::path::Path;

const TIMEOUT: &str = "The shared Bash guard timed out while checking the command.";

pub(super) fn decide(f: &dyn Facts, cmd: &str, cwd: &Path) -> Value {
    let payload = json!({"tool_input":{"command":cmd},"cwd":cwd});
    let result = crate::external::guard::strict(&payload);
    decision(&result).unwrap_or_else(|reason| {
        log(&f.home(), "guard-bash-agy fail-closed", reason);
        reply(Some(reason))
    })
}
pub(super) fn decision(
    result: &std::io::Result<subprocess::Capture>,
) -> Result<Value, &'static str> {
    match result {
        Ok(output) => {
            translate(output.exit_status.code(), &output.stdout, &output.stderr).ok_or(ERROR)
        }
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(TIMEOUT),
        Err(_) => Err(ERROR),
    }
}
pub(super) fn translate(status: Option<u32>, out: &[u8], err: &[u8]) -> Option<Value> {
    match status? {
        2 => {
            let reason = std::str::from_utf8(err).ok()?.trim();
            (!reason.is_empty()).then(|| reply(Some(reason)))
        }
        0 if out.is_empty() => Some(reply(None)),
        0 => structured(&serde_json::from_slice(out).ok()?),
        _ => None,
    }
}
fn structured(data: &Value) -> Option<Value> {
    let hook = &data["hookSpecificOutput"];
    if hook["hookEventName"] != "PreToolUse"
        || hook.get("updatedInput").is_some()
        || data.get("continue").is_some_and(|v| v != true)
    {
        return None;
    }
    let reason = match &hook["permissionDecisionReason"] {
        Value::Null => None,
        Value::String(s) => (!s.is_empty()).then_some(s.as_str()),
        _ => return None,
    };
    match hook["permissionDecision"].as_str()? {
        "allow" | "defer" => Some(reply(None)),
        "ask" if reason.is_some_and(|r| r.starts_with(super::DOWNLOAD)) => {
            Some(reply(Some(super::ASK_FIRST)))
        }
        "ask" => Some(
            json!({"decision":"force_ask","reason":reason.unwrap_or("The shared Bash guard requested approval.")}),
        ),
        "deny" => Some(reply(Some(
            reason.unwrap_or("The shared Bash guard denied the command."),
        ))),
        _ => None,
    }
}
