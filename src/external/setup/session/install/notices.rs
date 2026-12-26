use super::Session;
use crate::external::setup::uninstall::Record;
impl Session {
    pub(super) fn config_notices(&self, config: &str, record: Option<&Record>) -> Vec<String> {
        let mut notes = vec![];
        let legacy = self.facts.layout.claude().join("ai-agent-orchestration");
        if legacy.join("hooks/guard-bash.py").is_file() {
            let suffix = record.map_or("", |r| {
                r.restore_notice(&self.facts.layout.home, &mut notes)
            });
            notes.push(format!(
                "Keep {} for existing sessions{suffix}. Setup uses {}.",
                legacy.display(),
                self.facts.layout.repo.display()
            ));
        }
        let Some(original) = &self.original else {
            return notes;
        };
        let path = self.facts.settings.path.display();
        let old = self.facts.layout.claude().join("orchestration.env");
        if old.is_file() {
            notes.push(format!(
                "{} is not read any more. {path} wins",
                old.display()
            ));
        }
        let (Ok(before), Ok(after)) = (
            original.parse::<toml::Table>(),
            config.parse::<toml::Table>(),
        ) else {
            return notes;
        };
        retired(&before, &after, &path, &mut notes);
        notes
    }
}

fn retired(
    before: &toml::Table,
    after: &toml::Table,
    path: &std::path::Display<'_>,
    notes: &mut Vec<String>,
) {
    let mut dropped = vec![];
    for (section, key) in [
        ("pr", "repos"),
        ("audit", "git_watch_repos"),
        ("focus", "skip_architects"),
        ("pr_tabs", "topics"),
    ] {
        let has = |doc: &toml::Table| doc.get(section).and_then(|s| s.get(key)).is_some();
        if !has(before) {
            continue;
        }
        let name = format!("{section}.{key}");
        if has(after) {
            notes.push(format!(
                "{path}: cannot drop {name} in place; edit it by hand"
            ));
        } else if section == "pr_tabs" {
            notes.push(format!(
                "{path}: removed pr_tabs.topics (architect grouping is automatic)"
            ));
        } else {
            dropped.push(name);
        }
    }
    if !dropped.is_empty() {
        notes.push(format!(
            "dropped {path}: {} (repos and architects come from the open work)",
            dropped.join(" ")
        ));
    }
}
