use super::{Block, END, Facts, START, scoped};
const FILE_BYTES: usize = 24_000;
const TOKENS: usize = 20_000;

#[derive(Default)]
pub(crate) struct Notices {
    pub(crate) skipped: Vec<String>,
    pub(crate) warnings: Vec<String>,
}

impl Facts {
    pub(crate) fn rule_notices(&self) -> Notices {
        let mut notes = Notices::default();
        let claude = self.layout.claude().join("CLAUDE.md");
        let text = self.content(&claude).unwrap_or_default();
        for path in &self.instructions.unsafe_rules {
            let reason = if self.instructions.shared_claude
                && path == &self.layout.codex.join("AGENTS.md")
            {
                "is your CLAUDE.md"
            } else {
                "cannot resolve symlink"
            };
            notes.skipped.push(format!("{} {reason}", path.display()));
        }
        if !self.links_only
            && text.contains("Agent orchestration: architect, never worker")
            && !text.contains("<!-- orchestration:start")
        {
            notes.skipped.push(format!(
                "{} wrap once with orchestration:start and orchestration:end markers",
                claude.display()
            ));
        }
        let codex = notes.skipped.len();
        self.codex_notices(&mut notes);
        let include_codex = codex == notes.skipped.len()
            && !self
                .instructions
                .unsafe_rules
                .contains(&self.layout.codex.join("AGENTS.md"));
        self.rule_sizes(&mut notes, text, include_codex);
        notes
    }

    fn codex_notices(&self, notes: &mut Notices) {
        let path = self.layout.codex.join("AGENTS.md");
        let old = self.content(&path).unwrap_or_default();
        if matches!(Block::parse(old, START, END), Block::Invalid) {
            notes.skipped.push(format!(
                "{}: orchestration-rules markers are incomplete or ambiguous",
                path.display()
            ));
        }
        let file = self.layout.codex.join("AGENTS.override.md");
        if self.content(&file).is_some_and(|s| !s.trim().is_empty()) {
            notes
                .warnings
                .push(format!("{} makes Codex ignore AGENTS.md", file.display()));
        }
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
