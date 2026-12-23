use crate::tui::settings::{App, Focus, Page, Result, Side};
use crossterm::event::KeyCode as Key;

impl App {
    pub(in crate::tui::settings) fn browse(&mut self, key: Key) -> Result<()> {
        match key {
            Key::Char('a') => return self.apply(),
            Key::Tab | Key::BackTab => {
                let side = if self.side == Side::List {
                    Side::Page
                } else {
                    Side::List
                };
                self.focus_page(side);
                return Ok(());
            }
            Key::Char('/') if self.side == Side::List || !self.doctor_open() => {
                self.start_search();
                return Ok(());
            }
            _ => (),
        }
        if self.side == Side::List {
            self.list_key(key);
            return Ok(());
        }
        if key == Key::Left {
            self.focus_page(Side::List);
            return Ok(());
        }
        self.page_key(key)
    }

    fn list_key(&mut self, key: Key) {
        match key {
            Key::Up | Key::Down => self.move_page(key),
            Key::Right | Key::Enter => self.focus_page(Side::Page),
            Key::Char('q') | Key::Esc => self.quit(),
            _ => (),
        }
    }

    fn page_key(&mut self, key: Key) -> Result<()> {
        if self.update_open() && self.update.scroll_key(key) {
            return Ok(());
        }
        if self.update_open() && key == Key::Char('u') {
            self.update.apply();
            return Ok(());
        }
        if self.doctor_open() && self.doctor_key(key) {
            return Ok(());
        }
        match key {
            Key::Esc if self.query.is_some() => self.leave_search(),
            Key::Char('q') | Key::Esc => self.quit(),
            Key::Char('/') => self.start_search(),
            Key::Char('o') if self.page == Page::Advanced && self.query.is_none() => {
                self.open_editor = true;
            }
            _ if self.sidebar_open() => self.sidebar_key(key),
            _ => return self.selected(key),
        }
        Ok(())
    }

    fn start_search(&mut self) {
        self.side = Side::Page;
        self.focus = Focus::Filter;
        self.query = Some(tui_input::Input::default());
        self.index = 0;
    }

    fn quit(&mut self) {
        self.focus = if self.changes() == 0 && self.draft.pending.is_empty() {
            Focus::Exit
        } else {
            Focus::Close
        };
    }
}
