use super::{App, Focus, Hit, Result};
use crossterm::event::KeyCode as Key;
impl App {
    pub(super) fn click(&mut self, x: u16, y: u16) -> Result<()> {
        if !matches!(self.focus, Focus::Browse) {
            return Ok(());
        }
        if self.update_open()
            && let Some(key) = self.update.click(x, y)
        {
            return self.browse(key);
        }
        let Some((_, hit)) = self
            .hits
            .iter()
            .find(|(rect, _)| rect.contains((x, y).into()))
            .copied()
        else {
            return Ok(());
        };
        match hit {
            Hit::Doctor(button) => self.doctor_click(button),
            Hit::Tab(tab) => self.visit(tab),
            Hit::Open => self.open_editor = true,
            Hit::Row(index) => {
                self.index = index;
                if x < 30 {
                    return Ok(());
                }
                return self.browse(if self.status_open() {
                    Key::Char(' ')
                } else {
                    Key::Enter
                });
            }
        }
        Ok(())
    }
}
