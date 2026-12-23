use super::{App, Focus, Result};

impl App {
    pub(super) fn changes(&self) -> usize {
        self.draft.edits.len() + self.sidebar.changes()
    }

    pub(super) fn apply(&mut self) -> Result<()> {
        if self.sidebar.changes() > 0 {
            self.store.check_save(&self.draft)?;
        }
        let sidebar = self.sidebar.write()?;
        self.notice = self.store.save(&mut self.draft)?.into();
        if let Some((data, groups, icons)) = sidebar {
            self.sidebar.set(&data, groups, icons);
            if self.notice == "nothing to apply" {
                self.notice = "Sidebar saved".into();
            }
        }
        if matches!(self.focus, Focus::Close) {
            self.focus = Focus::Exit;
        }
        Ok(())
    }
}
