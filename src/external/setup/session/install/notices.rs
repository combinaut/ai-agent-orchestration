use super::Session;
impl Session {
    pub(super) fn config_notices(&self, config: &str) -> Vec<String> {
        let mut notes = vec![];
        if let Some(old) = &self.legacy {
            for key in old.lines().filter_map(|l| {
                l.trim()
                    .trim_start_matches("export ")
                    .split_once("=")
                    .map(|p| p.0)
            }) {
                let new = crate::domain::setup::config::renamed(key);
                if new != key {
                    notes.push(format!("renamed {key} to {new}"));
                }
            }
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
        let mut dropped = vec![];
        for (section, key) in [
            ("pr", "repos"),
            ("audit", "git_watch_repos"),
            ("focus", "skip_architects"),
            ("pr_tabs", "topics"),
        ] {
            let has = |doc: &toml::Table| doc.get(section).and_then(|s| s.get(key)).is_some();
            if !has(&before) {
                continue;
            }
            let name = format!("{section}.{key}");
            if has(&after) {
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
        notes
    }
}
