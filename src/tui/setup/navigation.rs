use super::{App, Frame, Page, theme};
use ratatui::{
    layout::{
        Constraint::{Length, Min},
        Layout, Rect,
    },
    text::Line,
    widgets::{Block, Borders},
};

#[derive(Default)]
pub(super) struct Buttons {
    pub back: Rect,
    pub next: Rect,
}

impl App {
    pub(super) fn back(&mut self) {
        match self.page {
            Page::Check => self.visit(Page::Exit),
            Page::Tools => self.visit(Page::Check),
            Page::Models(i) => self.return_to_tool(i),
            Page::Settings => self.visit(Page::Tools),
            Page::Plan if self.undo == Some(true) => self.undo = Some(false),
            Page::Plan if self.form.fields.is_empty() => self.visit(Page::Tools),
            Page::Plan => self.visit(Page::Settings),
            _ => (),
        }
    }

    fn return_to_tool(&mut self, index: usize) {
        self.visit(Page::Tools);
        self.index = index;
    }

    pub(super) fn next(&mut self) {
        match self.page {
            Page::Check => self.visit(Page::Tools),
            Page::Tools if self.form.fields.is_empty() => self.visit(Page::Plan),
            Page::Tools => self.visit(Page::Settings),
            Page::Models(i) => self.return_to_tool(i),
            Page::Settings => self.visit(Page::Plan),
            Page::Plan => self.page = Page::Install,
            Page::Done => self.visit(Page::Exit),
            _ => (),
        }
    }

    fn forward(&self) -> &'static str {
        match self.page {
            Page::Plan if self.undo == Some(true) => "[ Confirm undo → ]",
            Page::Plan if !self.error.is_empty() => "[ Review setup → ]",
            Page::Plan => "[ Install → ]",
            _ => "[ Next → ]",
        }
    }

    fn keys(&self) -> &'static str {
        match self.page {
            Page::Check => "q quit",
            Page::Tools if self.index == 0 => "↑↓ move · → models",
            Page::Tools => "↑↓ move · Space on/off · → models",
            Page::Models(_) | Page::Settings => "↑↓ move · type to edit",
            Page::Plan if self.undo == Some(true) => "",
            Page::Plan if !self.error.is_empty() => "q quit",
            Page::Plan => match self.selected() {
                Some((i, _)) if self.groups[i].open => "↑↓ move · ← close group",
                Some(_) => "↑↓ move · → open group",
                None => "q quit",
            },
            _ => "",
        }
    }

    pub(super) fn navigation_height(&self) -> u16 {
        match self.page {
            Page::Done => 1,
            Page::Install | Page::Exit => 0,
            _ => 3,
        }
    }

    pub(super) fn navigation(&mut self, f: &mut Frame, area: Rect) {
        self.buttons = Buttons::default();
        if self.page == Page::Done {
            f.render_widget(Line::from("Enter close").style(theme::FOOTER), area);
            return;
        }
        if area.is_empty() {
            return;
        }
        let [rule, buttons, keys] = Layout::vertical([Length(1); 3]).areas(area);
        f.render_widget(
            Block::default()
                .borders(Borders::TOP)
                .border_style(theme::FOOTER),
            rule,
        );
        let next = Line::from(self.forward()).style(theme::ACTIVE);
        let back = Line::from("[ ← Back ]").style(theme::SELECTED);
        let [left, _, right] =
            Layout::horizontal([Length(width(&back)), Min(0), Length(width(&next))]).areas(buttons);
        if self.page != Page::Check {
            self.buttons.back = left;
            f.render_widget(back, left);
        }
        self.buttons.next = right;
        f.render_widget(next, right);
        self.draw_keys(f, keys);
    }

    fn draw_keys(&self, f: &mut Frame, area: Rect) {
        let mut own = self.keys().to_owned();
        if self.page == Page::Plan && self.undo == Some(false) {
            own.push_str(" · u undo setup");
        }
        let nav = match self.page {
            Page::Check => "Esc quit · Enter next",
            Page::Plan if self.undo == Some(true) => "Esc back · Enter confirm",
            Page::Plan if !self.error.is_empty() => "Esc back · Enter review",
            Page::Plan => "Esc back · Enter install",
            _ => "Esc back · Enter next",
        };
        let nav = Line::from(nav).style(theme::FOOTER);
        let [left, right] = Layout::horizontal([Min(0), Length(width(&nav))]).areas(area);
        f.render_widget(Line::from(own).style(theme::FOOTER), left);
        f.render_widget(nav.right_aligned(), right);
    }
}
fn width(line: &Line<'_>) -> u16 {
    u16::try_from(line.width()).unwrap_or(u16::MAX)
}
