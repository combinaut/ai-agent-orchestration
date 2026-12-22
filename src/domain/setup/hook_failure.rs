use super::{
    Facts,
    hooks::{bash, guard_command, outdated},
};
use serde_json::Value;

pub(super) fn supports_block(facts: &Facts) -> bool {
    facts
        .integration
        .claude_version
        .as_ref()
        .is_some_and(|v| *v >= semver::Version::new(2, 1, 295))
}

pub(crate) fn guard_failure_notices(facts: &Facts) -> impl Iterator<Item = &'static str> {
    let version = (!facts.links_only && !supports_block(facts)).then_some(
        "Blocking Bash when the guard fails requires Claude Code 2.1.295 or later. Setup could not verify a supported version.",
    );
    let explicit = (!facts.links_only && continues_on_failure(facts)).then_some(
        "The Bash guard has onFailure: continue. Claude Code can run Bash when the guard fails.",
    );
    version.into_iter().chain(explicit)
}

fn continues_on_failure(facts: &Facts) -> bool {
    let path = facts.layout.claude().join("settings.json");
    let Some(settings) = facts
        .content(&path)
        .and_then(|body| serde_json::from_str::<Value>(body).ok())
    else {
        return false;
    };
    let guard = guard_command(facts);
    settings["hooks"]["PreToolUse"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|group| bash(group["matcher"].as_str().unwrap_or("")))
        .filter_map(|group| group["hooks"].as_array())
        .flatten()
        .any(|hook| {
            hook["onFailure"] == "continue"
                && hook["command"]
                    .as_str()
                    .is_some_and(|cmd| cmd == guard || outdated(cmd, &guard))
        })
}
