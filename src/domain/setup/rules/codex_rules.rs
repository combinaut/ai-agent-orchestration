use super::{Action, Block, Entry, Facts, Files};
use std::{fmt::Write, path::PathBuf};

const START: &str = "# >>> ai-agent-orchestration Codex worker commands";
const END: &str = "# <<< ai-agent-orchestration Codex worker commands";
const PREFIXES: &[&[&str]] = &[
    #[cfg(feature = "remote")]
    &["orch", "remote", "take"],
    &["orch-signal"],
    &["orch-sweep-record"],
    &["github-write"],
    &["heavy-slot"],
    &["orch", "sweep", "post-review"],
    &["orch", "github", "poll"],
    &["orch", "legacy", "scan"],
];

impl super::super::Layout {
    pub(crate) fn codex_rules(&self) -> PathBuf {
        self.codex.join("rules/orch.rules")
    }
}

pub(in crate::domain::setup) fn refusal(facts: &Facts) -> Option<String> {
    let path = facts.layout.codex_rules();
    if [facts.layout.codex.clone(), facts.layout.codex.join("rules")]
        .iter()
        .any(|dir| !matches!(facts.entries.get(dir), None | Some(Entry::Directory)))
    {
        return Some(format!(
            "Check the Codex rules directory for {}",
            path.display()
        ));
    }
    let old = match facts.entries.get(&path) {
        Some(Entry::File(text)) => text,
        None => "",
        _ => {
            return Some(format!("Check the Codex rules file {}", path.display()));
        }
    };
    let block = Block::parse(old, START, END);
    if matches!(block, Block::Invalid) {
        return Some(format!(
            "Check the Codex rules markers in {}",
            path.display()
        ));
    }
    None
}

pub(in crate::domain::setup) fn sync(facts: &Facts, out: &mut Vec<Action>, files: &mut Files) {
    let path = facts.layout.codex_rules();
    let old = facts.content(&path).unwrap_or_default();
    if let Some(text) = Block::parse(old, START, END).patch(old, &render(facts), false) {
        facts.write_with_backup(path.clone(), out);
        files.insert(path, text);
    }
}

fn render(facts: &Facts) -> String {
    let mut text = format!("{START}\n");
    for prefix in PREFIXES {
        let full = facts.layout.home.join(".local/bin").join(prefix[0]);
        rule(&mut text, prefix[0], &prefix[1..]);
        rule(&mut text, &full.to_string_lossy(), &prefix[1..]);
    }
    let _ = writeln!(text, "{END}");
    text
}

fn rule(text: &mut String, command: &str, tail: &[&str]) {
    let args = std::iter::once(command)
        .chain(tail.iter().copied())
        .collect::<Vec<_>>();
    let args = serde_json::json!(args);
    let _ = writeln!(text, "prefix_rule(pattern={args}, decision=\"allow\")");
}
