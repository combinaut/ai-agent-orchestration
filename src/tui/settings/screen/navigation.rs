use super::{App, Frame, Hit, Line, Rect, Side, highlight, take};
use crate::tui::settings::{PAGES, Page};
use crate::tui::theme;
use ratatui::style::Stylize;

const SPLIT_WIDTH: u16 = 72;
const LIST_WIDTH: u16 = 22;

pub(super) fn compact(frame: &Frame) -> bool {
    frame.area().width < SPLIT_WIDTH
}

pub(super) fn split(frame: &mut Frame, area: Rect, side: Side) -> (Rect, Rect) {
    if compact(frame) {
        return match side {
            Side::List => (area, Rect::ZERO),
            Side::Page => (Rect::ZERO, area),
        };
    }
    let list = Rect::new(area.x, area.y, LIST_WIDTH, area.height);
    let divider = Rect::new(list.right(), area.y, 1, area.height);
    let x = divider.right() + 2;
    let page = Rect::new(x, area.y, area.right().saturating_sub(x), area.height);
    for y in divider.top()..divider.bottom() {
        frame.render_widget(
            Line::from("│").style(theme::HINT),
            Rect::new(divider.x, y, 1, 1),
        );
    }
    (list, page)
}

impl App {
    pub(super) fn navigation(&mut self, frame: &mut Frame, area: Rect) {
        if area.is_empty() {
            return;
        }
        let compact = compact(frame);
        let mut list = area;
        let selected = if self.query.is_some() {
            self.current().map(|row| row.page)
        } else {
            Some(self.page)
        };
        let skip = selected.map_or(0, |page| (page as u16 + 2).saturating_sub(list.height));
        if skip == 0 {
            frame.render_widget(Line::from("  Sidebar").bold(), take(&mut list, 1));
        }
        for (page, name) in PAGES.into_iter().skip(usize::from(skip.saturating_sub(1))) {
            self.navigation_row(
                frame,
                take(&mut list, 1),
                page,
                name,
                compact,
                selected == Some(page),
            );
        }
    }

    fn navigation_row(
        &mut self,
        frame: &mut Frame,
        row: Rect,
        page: Page,
        name: &str,
        compact: bool,
        open: bool,
    ) {
        if row.is_empty() {
            return;
        }
        let prefix = if open { "▸ " } else { "  " };
        let indent = if page.is_sidebar() { "  " } else { "" };
        let pending = if self.page_changed(page) { " •" } else { "" };
        frame.render_widget(Line::from(format!("{prefix}{indent}{name}{pending}")), row);
        if open && self.side == Side::List {
            highlight(frame, row);
        }
        self.hits.push((row, Hit::Page(page, compact)));
    }
}
