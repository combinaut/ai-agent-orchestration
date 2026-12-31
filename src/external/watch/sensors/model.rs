use super::{Path, Sensors, Value, read, rollout};

fn safe_id(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\', '\0']) && !matches!(id, "." | "..")
}

impl Sensors {
    /// Reads the live Claude model for a pane or session without requiring token files.
    pub(crate) fn claude_model(&self, pane: &str, session: &str) -> Option<String> {
        if !safe_id(session) {
            return None;
        }
        self.pane_claude_model(pane, session)
            .or_else(|| self.claude_session_model(session))
    }

    fn pane_claude_model(&self, pane: &str, session: &str) -> Option<String> {
        if !safe_id(pane) {
            return None;
        }
        let path = self.claude.join("panes").join(pane);
        let raw = read(&path, 256).ok()?;
        let target = raw.trim();
        let active = safe_id(target) && self.fresh(&path, session);
        active.then(|| self.claude_session_model(target)).flatten()
    }

    fn claude_session_model(&self, sid: &str) -> Option<String> {
        if let Ok(raw) = read(&self.claude.join(format!("{sid}.model")), 256) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
        let raw = read(&self.claude.join(format!("{sid}.usage")), 32768).ok()?;
        let value: Value = serde_json::from_str(&raw).ok()?;
        value["model"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }

    /// Reads the live Codex model from the rollout tail or state database without requiring token counts.
    pub(crate) fn codex_model(&self, session: &str) -> Option<String> {
        if !safe_id(session) {
            return None;
        }
        let entry: Option<(String, Option<String>)> = self.db.as_ref().and_then(|db| {
            db.query_row(
                "SELECT rollout_path,substr(model,1,256) FROM threads WHERE id=?",
                [session],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
        });
        let (path, db_model) = entry.unwrap_or_default();
        let db_model = db_model.filter(|m| !m.is_empty());
        let Ok(root) = self.codex.join("sessions").canonicalize() else {
            return db_model;
        };
        let resolved = Path::new(&path)
            .canonicalize()
            .ok()
            .filter(|p| p.starts_with(&root))
            .or_else(|| rollout::locate(&root, session))
            .and_then(|p| p.canonicalize().ok())
            .filter(|p| p.starts_with(&root));
        match resolved {
            Some(file) => rollout::model(&file, session, db_model.clone()).or(db_model),
            None => db_model,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Paths;
    use std::fs;

    #[test]
    fn claude_model_reads_model_file_without_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(|k| match k {
            "HOME" => Some(dir.path().as_os_str().to_owned()),
            _ => None,
        })
        .unwrap();
        let usage = paths.claude.root().join("context-usage");
        fs::create_dir_all(&usage).unwrap();
        fs::write(usage.join("s1.model"), "claude-opus-4-6\n").unwrap();
        let sensors = Sensors::new(&paths);
        assert_eq!(
            sensors.claude_model("p1", "s1").as_deref(),
            Some("claude-opus-4-6")
        );
    }

    #[test]
    fn codex_model_reads_rollout_without_token_count() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(|k| match k {
            "HOME" => Some(dir.path().as_os_str().to_owned()),
            _ => None,
        })
        .unwrap();
        let sessions = dir.path().join(".codex/sessions");
        fs::create_dir_all(&sessions).unwrap();
        fs::write(
            sessions.join("rollout-c1.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"c1\"}}\n{\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-5.4\"}}\n",
        )
        .unwrap();
        let sensors = Sensors {
            starts: std::collections::BTreeMap::default(),
            claude: paths.claude.root().join("context-usage"),
            codex: dir.path().join(".codex"),
            db: None,
            cache: Value::Null,
        };
        assert_eq!(sensors.codex_model("c1").as_deref(), Some("gpt-5.4"));
    }

    #[test]
    fn claude_model_ignores_old_pane_mapping_without_session() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(|k| match k {
            "HOME" => Some(dir.path().as_os_str().to_owned()),
            _ => None,
        })
        .unwrap();
        let usage = paths.claude.root().join("context-usage");
        let panes = usage.join("panes");
        fs::create_dir_all(&panes).unwrap();
        fs::write(usage.join("old-sid.model"), "old-model\n").unwrap();
        fs::write(usage.join("new-sid.model"), "new-model\n").unwrap();
        let pane_file = panes.join("p1");
        fs::write(&pane_file, "old-sid\n").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&pane_file)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        let sensors = Sensors::new(&paths);
        assert_eq!(sensors.claude_model("p1", ""), None);
        assert_eq!(
            sensors.claude_model("p1", "new-sid").as_deref(),
            Some("new-model")
        );
    }
}
