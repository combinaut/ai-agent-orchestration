use super::{App, Error, Focus, Page, Result, Side};
use crate::tui::widgets::{field, step};
use crossterm::event::{KeyCode as Key, KeyEvent};

pub(super) const PAGES: [(Page, &str); 11] = [
    (Page::Order, "Order & colours"),
    (Page::Rows, "Rows"),
    (Page::Marks, "Marks & timing"),
    (Page::Theme, "Theme & tab bar"),
    (Page::Status, "Status line"),
    (Page::Panels, "Panels"),
    (Page::Models, "Models"),
    (Page::SourceControl, "Source control"),
    (Page::Doctor, "Doctor"),
    (Page::Update, "Update"),
    (Page::Advanced, "Advanced"),
];

pub(crate) const START_PAGE_ENV: &str = "ORCH_SETTINGS_PAGE";

impl Page {
    pub(crate) fn named(name: &str) -> Result<Self> {
        let name = name_key(name);
        match name.as_str() {
            "appearance" | "sidebar" | "orderandcolours" | "orderandcolors" | "ordercolors" => {
                Ok(Self::Order)
            }
            "status" | "statuslineblocks" => Ok(Self::Status),
            "popups" | "todo" => Ok(Self::Panels),
            _ => PAGES
                .iter()
                .find_map(|&(page, title)| (name_key(title) == name).then_some(page))
                .ok_or_else(|| {
                    Error("Unknown settings page. See Settings for the page names.".into())
                }),
        }
    }

    pub(crate) fn title(self) -> &'static str {
        PAGES[self as usize].1
    }

    pub(super) fn is_sidebar(self) -> bool {
        matches!(self, Self::Order | Self::Rows | Self::Marks | Self::Theme)
    }
}

impl App {
    pub(super) fn filter(&mut self, key: KeyEvent) {
        let Some(query) = &mut self.query else { return };
        match key.code {
            Key::Enter if !query.value().is_empty() => self.focus = Focus::Browse,
            Key::Esc | Key::Enter => self.leave_search(),
            _ => {
                field(query, key, 64);
                self.index = 0;
            }
        }
    }

    pub(super) fn leave_search(&mut self) {
        let selected = self
            .current()
            .filter(|_| self.query.as_ref().is_some_and(|q| !q.value().is_empty()));
        self.visit(selected.map_or(self.page, |r| r.page));
        if let Some(row) = selected {
            self.index = self
                .visible()
                .iter()
                .position(|r| r.setting.key == row.setting.key)
                .unwrap_or_default();
        }
    }

    pub(super) fn update_open(&self) -> bool {
        self.page == Page::Update && self.query.is_none()
    }

    pub(in crate::tui) fn poll_update(&mut self) -> bool {
        self.update.poll() && self.update_open()
    }

    pub(super) fn visit(&mut self, page: Page) {
        let load_sidebar = page.is_sidebar() && !self.page.is_sidebar();
        self.page = page;
        self.focus = Focus::Browse;
        self.index = 0;
        self.query = None;
        self.notice.clear();
        self.refresh();
        self.sidebar.select(0);
        if load_sidebar {
            self.notice = self.sidebar.open();
        }
        match page {
            Page::Status if self.doctor.live => {
                self.status_values = crate::external::statusline::Preview::probe();
            }
            Page::Update if self.doctor.live => self.update.open(),
            Page::Doctor => self.doctor.open(),
            _ => (),
        }
    }

    pub(super) fn move_page(&mut self, key: Key) {
        let next = PAGES[step(self.page as usize, key, PAGES.len())].0;
        if next != self.page {
            self.visit(next);
        }
    }

    pub(super) fn page_changed(&self, page: Page) -> bool {
        self.sidebar.pending(page)
            || self
                .rows
                .iter()
                .any(|row| row.page == page && self.draft.edits.contains_key(row.setting.env))
    }

    pub(super) fn focus_page(&mut self, side: Side) {
        if self.query.is_some() && side == Side::List {
            self.leave_search();
        }
        self.side = side;
    }

    pub(in crate::tui) fn editor(&mut self) {
        self.open_editor = false;
        self.notice = self
            .store
            .edit()
            .err()
            .map_or_else(String::new, |e| e.to_string());
        self.refresh();
    }
}

fn name_key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
