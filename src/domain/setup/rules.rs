use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

use super::{Action, Entry, Facts};

mod agy;
pub(super) mod codex_rules;
mod notices;
type Files = std::collections::BTreeMap<PathBuf, String>;
impl Facts {
    pub(crate) fn instruction(&self, path: &Path) -> Option<PathBuf> {
        [
            self.layout.claude().join("CLAUDE.md"),
            self.layout.codex.join("AGENTS.md"),
        ]
        .into_iter()
        .find(|p| match self.entries.get(p) {
            Some(Entry::Link {
                resolved: Some(dest),
                ..
            }) => dest == path,
            Some(Entry::Link { target, .. }) => {
                p.parent().is_some_and(|dir| dir.join(target) == path)
            }
            _ => p == path,
        })
    }
}
mod refusal;

pub(crate) const START: &str = "<!-- orchestration-rules:start (managed by ai-agent-orchestration install.sh; edits inside are replaced) -->";
pub(crate) const END: &str = "<!-- orchestration-rules:end -->";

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

pub(super) fn sync(facts: &Facts, out: &mut Vec<Action>) -> Files {
    let mut files = Files::new();
    agy::agy(facts, out, &mut files);
    agy::agy_hooks(facts, out, &mut files);
    codex_rules::sync(facts, out, &mut files);
    let claude = facts.layout.claude().join("CLAUDE.md");
    let mut text = facts.content(&claude).map(String::from);
    if !facts.links_only
        && !facts.instructions.unsafe_rules.contains(&claude)
        && let Some(new) = claude_patch(
            text.as_deref().unwrap_or_default(),
            &facts.instructions.snippet,
        )
    {
        write_instructions(facts, claude.clone(), out, &mut files, &new);
        text = Some(new);
    }
    codex(facts, &claude, text.as_deref(), out, &mut files);
    files
}

fn write_instructions(
    facts: &Facts,
    path: PathBuf,
    out: &mut Vec<Action>,
    files: &mut Files,
    body: &str,
) {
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
    if let Some(Action::Write(p)) = out.last() {
        files.insert(p.clone(), body.into());
    }
}

fn codex(
    facts: &Facts,
    claude: &Path,
    text: Option<&str>,
    out: &mut Vec<Action>,
    files: &mut Files,
) {
    let dest = facts.layout.codex.join("AGENTS.md");
    if facts.instructions.unsafe_rules.contains(&dest) {
        return;
    }
    let mut block = format!(
        "{START}\nCopied from your Claude global rules. Edit those files, then run orch setup.\n"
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
    if let Some(body) = Block::parse(old, START, END).patch(old, &block, protected) {
        write_instructions(facts, dest, out, files, &body);
    }
}
