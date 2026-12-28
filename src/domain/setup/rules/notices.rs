use super::{Block, END, Facts, START, scoped};
use std::{collections::BTreeMap, path::PathBuf};
const FILE_BYTES: usize = 24_000;
const TOKENS: usize = 20_000;

#[derive(Default)]
pub(crate) struct Notices {
    pub(crate) skipped: Vec<String>,
    pub(crate) warnings: Vec<String>,
}

impl Facts {
    pub(in crate::domain::setup) fn skipped_rules(&self) -> BTreeMap<PathBuf, String> {
        let mut skipped = BTreeMap::new();
        for path in &self.instructions.unsafe_rules {
            let reason = if self.instructions.shared_claude
                && path == &self.layout.codex.join("AGENTS.md")
            {
                "is your CLAUDE.md"
            } else if self.instructions.shared_personal
                && path == &self.layout.codex.join("AGENTS.md")
            {
                "is a personal Claude rule"
            } else {
                "cannot resolve symlink. Repair the link or replace it with a regular file"
            };
            skipped.insert(path.clone(), format!("{} {reason}", path.display()));
        }
        self.claude_notice(&mut skipped);
        let path = self.layout.codex.join("AGENTS.md");
        let old = self.content(&path).unwrap_or_default();
        if matches!(Block::parse(old, START, END), Block::Invalid) {
            skipped.entry(path.clone()).or_insert_with(|| {
                format!(
                    "{}: orchestration-rules markers are incomplete or ambiguous. Restore one matching start and end pair",
                    path.display()
                )
            });
        }
        skipped
    }

    fn claude_notice(&self, skipped: &mut BTreeMap<PathBuf, String>) {
        let claude = self.layout.claude().join("CLAUDE.md");
        let text = self.content(&claude).unwrap_or_default();
        let snippet = &self.instructions.snippet;
        if !self.links_only
            && let (Some(start), Some(end)) = (snippet.lines().next(), snippet.lines().next_back())
            && matches!(Block::parse(text, start, end), Block::Invalid)
        {
            skipped.insert(
                claude.clone(),
                format!(
                    "{}: orchestration markers are incomplete or ambiguous. Restore one matching start and end pair",
                    claude.display()
                ),
            );
        } else if !self.links_only
            && text.contains("Agent orchestration: architect, never worker")
            && !text.contains("<!-- orchestration:start")
        {
            skipped.insert(
                claude.clone(),
                format!(
                    "{} wrap once with orchestration:start and orchestration:end markers",
                    claude.display()
                ),
            );
        }
    }

    pub(crate) fn rule_notices(&self) -> Notices {
        let mut notes = Notices::default();
        let skipped = self.skipped_rules();
        let include_codex = !skipped.contains_key(&self.layout.codex.join("AGENTS.md"));
        notes.skipped.extend(skipped.into_values());
        let file = self.layout.codex.join("AGENTS.override.md");
        if self.content(&file).is_some_and(|s| !s.trim().is_empty()) {
            notes
                .warnings
                .push(format!("{} makes Codex ignore AGENTS.md", file.display()));
        }
        let text = self
            .content(&self.layout.claude().join("CLAUDE.md"))
            .unwrap_or_default();
        self.rule_sizes(&mut notes, text, include_codex);
        notes
    }

    fn rule_sizes(&self, notes: &mut Notices, claude: &str, include_codex: bool) {
        let mut total = 0;
        let tools = if include_codex { 2 } else { 1 };
        let main = self.layout.claude().join("CLAUDE.md");
        let rules = self.instructions.rules.iter().map(|(p, s)| (p, s.as_str()));
        for (path, text) in std::iter::once((&main, claude)).chain(rules) {
            if path != &main && scoped(text) {
                notes.skipped.extend(
                    ["agy", "Codex"]
                        .into_iter()
                        .take(tools)
                        .map(|tool| format!("{} is path-scoped for {tool}", path.display())),
                );
                continue;
            }
            total += text.len();
            if text.len() > FILE_BYTES {
                notes.warnings.push(format!(
                    "{} is {} bytes. agy cuts a rule file at {FILE_BYTES} bytes",
                    path.display(),
                    text.len()
                ));
            }
        }
        if total / 4 > TOKENS {
            notes.warnings.push(format!(
                "Rules total {total} bytes, over agy's {TOKENS}-token budget"
            ));
        }
    }
}
