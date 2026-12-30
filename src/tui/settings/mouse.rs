use super::{App, Focus, Hit, Result, Side};
use crossterm::event::KeyCode as Key;

impl App {
    pub(super) fn click(&mut self, x: u16, y: u16) -> Result<()> {
        let hit = self
            .hits
            .iter()
            .find(|(rect, _)| rect.contains((x, y).into()))
            .copied();
        if let Focus::Edit(_, super::Editor::Pick(picker)) = &mut self.focus
            && let Some((_, Hit::Pick(index))) = hit
            && index < picker.choices.len()
        {
            picker.index = index;
            return self.edit(Key::Enter.into());
        }
        if !matches!(self.focus, Focus::Browse) {
            return Ok(());
        }
        if self.sidebar.picking() {
            if let Some((_, Hit::Swatch(index))) = hit {
                self.sidebar.click_colour(index);
            }
            return Ok(());
        }
        match hit {
            Some((_, action)) => self.click_hit(action),
            None => self.click_update(x, y),
        }
    }

    fn click_hit(&mut self, hit: Hit) -> Result<()> {
        match hit {
            Hit::Doctor(button) => {
                self.side = Side::Page;
                self.doctor_click(button);
            }
            Hit::Page(page, compact) => {
                if page != self.page || self.query.is_some() {
                    self.visit(page);
                }
                self.side = if compact { Side::Page } else { Side::List };
            }
            Hit::PageHeading => self.side = Side::Page,
            Hit::BackToList => self.focus_page(Side::List),
            Hit::Open => {
                self.side = Side::Page;
                self.open_editor = true;
            }
            Hit::Update => {
                self.side = Side::Page;
                return self.browse(Key::Char('u'));
            }
            Hit::Apply => return self.browse(Key::Char('a')),
            Hit::Close => return self.browse(Key::Esc),
            Hit::Row(index) => return self.click_row(index, false),
            Hit::Value(index) => return self.click_row(index, true),
            Hit::Swatch(_) | Hit::Pick(_) => (),
        }
        Ok(())
    }

    fn click_update(&mut self, x: u16, y: u16) -> Result<()> {
        if self
            .hits
            .iter()
            .any(|(_, hit)| matches!(hit, Hit::PageHeading))
            && self.update_open()
            && let Some(hit) = self.update.click(x, y)
        {
            self.side = Side::Page;
            match hit {
                crate::tui::update::Hit::Key(key) => return self.browse(key),
                crate::tui::update::Hit::Link(url) => self.update.open_link(&url),
            }
        }
        Ok(())
    }

    fn click_row(&mut self, index: usize, open: bool) -> Result<()> {
        self.side = Side::Page;
        if self.sidebar_open() {
            self.sidebar.select(index);
        } else {
            self.index = index;
        }
        if !open {
            return Ok(());
        }
        self.browse(if self.status_open() {
            Key::Char(' ')
        } else {
            Key::Enter
        })
    }
}
