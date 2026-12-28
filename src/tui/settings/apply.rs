use super::{App, Focus, Result};

impl App {
    pub(super) fn changes(&self) -> usize {
        self.draft.edits.len() + self.sidebar.changes()
    }

    pub(super) fn apply(&mut self) -> Result<()> {
        if self.changes() == 0 && self.draft.pending.is_empty() {
            return Ok(());
        }
        if self.sidebar.changes() > 0 {
            self.store.check_save(&self.draft)?;
        }
        let sidebar = self.sidebar.write()?;
        let sidebar_saved = sidebar.is_some();
        if let Some((data, groups, icons)) = sidebar {
            self.sidebar.set(&data, groups, icons);
        }
        let status = self.draft.edits.contains_key("ORCH_STATUSLINE_BLOCKS");
        self.notice = self.store.save(&mut self.draft)?.into();
        if status {
            self.notice = match self.store.status_interval() {
                Some(seconds) => {
                    format!("Saved status line. Open chats refresh within {seconds}s.")
                }
                None => "Saved status line. Chats update after the next message.".into(),
            };
        }
        if sidebar_saved && self.notice == "nothing to apply" {
            self.notice = "Sidebar saved".into();
        }
        if matches!(self.focus, Focus::Close) {
            self.focus = Focus::Exit;
        }
        Ok(())
    }
}
