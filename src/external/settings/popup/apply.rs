use super::{Draft, Error, FileStore, Path, Result, draft_text, feed, problem, read, size};
use crate::domain::settings::{Setting, Store};

const STATUS_BLOCKS: &str = "statusline.blocks";

impl Store for FileStore {
    fn status_interval(&self) -> Option<u64> {
        let text = crate::external::publish::read(&self.claude_settings).ok()?;
        let doc: serde_json::Value = serde_json::from_str(&text).ok()?;
        let status = &doc["statusLine"];
        if status["command"] != crate::domain::statusline::COMMAND {
            return None;
        }
        status["refreshInterval"].as_u64().filter(|n| *n > 0)
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn edit(&self) -> Result<()> {
        crate::external::popup::edit(&self.path)
    }

    fn reload(&self, draft: &mut Draft) -> Result<()> {
        let text = read(&self.target()?).map_err(|e| problem(&e))?;
        draft.load(text.as_deref().unwrap_or_default())
    }

    fn check_save(&self, draft: &Draft) -> Result<()> {
        let changes = draft.changed();
        if needs_notification(draft, &changes) {
            feed::monitor(&self.coordinator.join("watchers"))?;
        }
        if changes.is_empty() {
            return Ok(());
        }
        self.check_text(draft, &changes)
            .map_err(|e| self.file_error(&e))
    }

    fn save(&self, draft: &mut Draft) -> Result<&'static str> {
        let changes = draft.changed();
        if changes.is_empty() && draft.pending.is_empty() {
            return Ok("nothing to apply");
        }
        let dir = self.coordinator.join("watchers");
        if needs_notification(draft, &changes) {
            feed::monitor(&dir).map_err(|error| monitor_error(error, changes.is_empty()))?;
        }
        if !changes.is_empty() {
            self.write(draft, &changes)
                .map_err(|e| self.file_error(&e))?;
        }
        for s in &changes {
            draft.revert(s);
            if notify(s) && !draft.pending.contains(&s.key) {
                draft.pending.push(s.key);
            }
        }
        if draft.pending.is_empty() {
            return Ok(if changes.iter().any(|s| s.key == STATUS_BLOCKS) {
                "Saved status line"
            } else {
                "Saved"
            });
        }
        feed::send(&dir, &draft.pending)
            .map_err(|e| Error(format!("{}: not sent: {e}", dir.display())))?;
        draft.pending.clear();
        Ok("Sent to the Coordinator")
    }
}

fn monitor_error(error: Error, saved: bool) -> Error {
    if saved {
        return Error("Changes saved but not sent. Start the Coordinator, then press a.".into());
    }
    error
}

impl FileStore {
    fn check_text(&self, draft: &Draft, changes: &[&Setting]) -> Result<()> {
        let old = read(&self.target()?).map_err(|e| problem(&e))?;
        let text = draft_text(&mut draft.clone(), changes, old.as_deref())?;
        size(&text).map_err(|e| problem(&e))
    }

    fn file_error(&self, error: &Error) -> Error {
        Error(format!("{}: {error}", self.path.display()))
    }
}

fn notify(setting: &Setting) -> bool {
    !matches!(
        setting.key,
        STATUS_BLOCKS | "architects.name_format" | "architects.name_separator"
    )
}

fn needs_notification(draft: &Draft, changes: &[&Setting]) -> bool {
    !draft.pending.is_empty() || changes.iter().any(|s| notify(s))
}
