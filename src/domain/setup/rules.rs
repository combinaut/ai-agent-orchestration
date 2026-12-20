use std::{
    collections::BTreeSet,
    fmt::Write,
    path::{Path, PathBuf},
};

use serde_json::json;

use super::{Action, Entry, Facts, hooks::quote};

const START: &str = "<!-- orchestration-rules:start (managed by ai-agent-orchestration install.sh; edits inside are replaced) -->";
const END: &str = "<!-- orchestration-rules:end -->";

fn scoped(text: &str) -> bool {
    let mut lines = text.lines();
    if lines.next() != Some("---") {
        return false;
    }
    let mut indent = None;
    let mut paths = false;
    for line in lines {
        if line == "---" {
            return paths;
        }
        let body = line.trim_start();
        if body.starts_with('#') || body.is_empty() {
            continue;
        }
        let spaces = line.len() - body.len();
        if *indent.get_or_insert(spaces) == spaces
            && body
                .split_once(':')
                .is_some_and(|(key, _)| key.trim_end() == "paths")
        {
            paths = true;
        }
    }
    false
}

enum Block {
    Absent,
    Managed(std::ops::Range<usize>),
    Invalid,
}

impl Block {
    fn parse(text: &str, start: &str, end: &str) -> Self {
        let mut markers = text.split_inclusive('\n').filter_map(|line| {
            let marker = line.trim_end_matches(['\r', '\n']);
            let offset = text.substr_range(line)?;
            (marker == start || marker == end).then_some((marker, offset))
        });
        match (markers.next(), markers.next(), markers.next()) {
            (None, None, None) => Self::Absent,
            (Some((a, first)), Some((b, last)), None) if a == start && b == end => {
                Self::Managed(first.start..last.end)
            }
            _ => Self::Invalid,
        }
    }

    fn patch(self, old: &str, block: &str, protected: bool) -> Option<String> {
        match self {
            Self::Absent if !protected => {
                let sep = if old.is_empty() || old.ends_with('\n') {
                    ""
                } else {
                    "\n"
                };
                Some(format!("{old}{sep}{block}"))
            }
            Self::Managed(range) if old[range.clone()].replace('\r', "") != block => Some(format!(
                "{}{block}{}",
                &old[..range.start],
                &old[range.end..]
            )),
            _ => None,
        }
    }
}

fn claude_patch(old: &str, snippet: &str) -> Option<String> {
    let start = snippet.lines().next()?;
    let end = snippet.lines().next_back()?;
    let protected = old.contains("Agent orchestration: architect, never worker");
    Block::parse(old, start, end).patch(old, snippet, protected)
}

fn include(block: &mut String, path: &Path, text: &str) {
    let _ = writeln!(block, "\n<!-- from {} -->\n", path.display());
    block.push_str(&text.replace('\r', ""));
    if !text.ends_with('\n') {
        block.push('\n');
    }
}

fn agy(facts: &Facts, out: &mut Vec<Action>) {
    let dir = facts.layout.plugin().join("rules");
    let mut keep = BTreeSet::new();
    for (path, text) in &facts.instructions.rules {
        if scoped(text) {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        let name = name.to_string_lossy();
        let dest = dir.join(format!("claude-{name}"));
        let wanted = format!(
            "---\ntrigger: always_on\n---\n@[{name}]({})",
            path.display()
        );
        if !matches!(facts.entries.get(&dest),Some(Entry::File(s)) if s.trim_end_matches('\n')==wanted)
        {
            facts.write_with_backup(dest.clone(), out);
        }
        keep.insert(dest);
    }
    let stale = facts.entries.iter().filter(|(path, entry)| {
        path.parent() == Some(&dir)
            && matches!(entry, Entry::File(_))
            && path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("claude-"))
            && !keep.contains(*path)
    });
    out.extend(stale.map(|(p, _)| Action::Remove(p.clone())));
}

fn agy_hooks(facts: &Facts, out: &mut Vec<Action>) {
    let path = facts.layout.plugin().join("hooks.json");
    let command = format!(
        "ORCH_CONFIG={} python3 -I -S ~/.claude/hooks/guard-bash-agy.py",
        quote(&facts.settings.path)
    );
    let expected =
        include_str!("agy-hooks.json").replace("\"@COMMAND@\"", &json!(command).to_string());
    if !matches!(facts.entries.get(&path),Some(Entry::File(text)) if text.trim_end_matches('\n') == expected.trim_end_matches('\n'))
    {
        facts.write_with_backup(path, out);
    }
}

pub(super) fn sync(facts: &Facts, out: &mut Vec<Action>) {
    agy(facts, out);
    agy_hooks(facts, out);
    let claude = facts.layout.claude().join("CLAUDE.md");
    let mut text = facts.content(&claude).map(String::from);
    if !facts.links_only
        && !facts.instructions.unsafe_rules.contains(&claude)
        && let Some(new) = claude_patch(
            text.as_deref().unwrap_or_default(),
            &facts.instructions.snippet,
        )
    {
        write_instructions(facts, claude.clone(), out);
        text = Some(new);
    }
    codex(facts, &claude, text.as_deref(), out);
}

fn write_instructions(facts: &Facts, path: PathBuf, out: &mut Vec<Action>) {
    match facts.entries.get(&path) {
        Some(Entry::Link {
            resolved: Some(target),
            ..
        }) => {
            out.push(Action::Backup(target.clone()));
            out.push(Action::Write(target.clone()));
        }
        Some(Entry::Link { target, .. }) => {
            out.push(Action::Write(path.parent().unwrap_or(&path).join(target)));
        }
        _ => facts.write_with_backup(path, out),
    }
}

fn codex(facts: &Facts, claude: &Path, text: Option<&str>, out: &mut Vec<Action>) {
    let dest = facts.layout.codex.join("AGENTS.md");
    if facts.instructions.unsafe_rules.contains(&dest) {
        return;
    }
    let mut block = format!(
        "{START}\nCopied from your Claude global rules. Edit those files, then run install.sh.\n"
    );
    if let Some(s) = text {
        include(&mut block, claude, s);
    }
    for (path, s) in &facts.instructions.rules {
        if !scoped(s) {
            include(&mut block, path, s);
        }
    }
    if block.lines().skip(1).any(|s| matches!(s, START | END)) {
        return;
    }
    let _ = writeln!(block, "{END}");
    let old = facts.content(&dest).unwrap_or_default();
    let protected = old.contains(START) || old.contains(END);
    if Block::parse(old, START, END)
        .patch(old, &block, protected)
        .is_some()
    {
        write_instructions(facts, dest, out);
    }
}
