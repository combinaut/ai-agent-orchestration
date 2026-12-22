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
    let policies = failure_policies(facts);
    let explicit = policies.continues.then_some(
        "The Bash guard has onFailure: continue. Claude Code can run Bash when the guard fails.",
    );
    let unset = policies.unset_on_pattern.then_some(
        "The Bash guard has no onFailure on a non-exact matcher. Claude Code can run Bash when the guard fails.",
    );
    version.into_iter().chain(explicit).chain(unset)
}

#[derive(Default)]
struct FailurePolicies {
    continues: bool,
    unset_on_pattern: bool,
}

fn failure_policies(facts: &Facts) -> FailurePolicies {
    let mut policies = FailurePolicies::default();
    if facts.links_only {
        return policies;
    }
    let path = facts.layout.claude().join("settings.json");
    let Some(settings) = facts
        .content(&path)
        .and_then(|body| serde_json::from_str::<Value>(body).ok())
    else {
        return policies;
    };
    let guard = guard_command(facts);
    for (matcher, hook) in bash_hooks(&settings) {
        if hook["command"]
            .as_str()
            .is_some_and(|cmd| cmd == guard || outdated(cmd, &guard))
        {
            policies.continues |= hook["onFailure"] == "continue";
            policies.unset_on_pattern |= matcher != "Bash" && hook.get("onFailure").is_none();
        }
    }
    policies
}

fn bash_hooks(settings: &Value) -> impl Iterator<Item = (&str, &Value)> {
    settings["hooks"]["PreToolUse"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|group| {
            let matcher = group["matcher"].as_str().unwrap_or("");
            group["hooks"]
                .as_array()
                .filter(|_| bash(matcher))
                .into_iter()
                .flatten()
                .map(move |hook| (matcher, hook))
        })
}
