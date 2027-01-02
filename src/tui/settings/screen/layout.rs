use super::{App, Focus, Frame, Hit, Line, Page, Rect};
use crate::tui::{
    theme::{HINT, clean},
    widgets::height,
    window,
};
use ratatui::{
    layout::Margin,
    style::Stylize,
    widgets::{Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

fn bottom(area: &mut Rect, n: u16) -> Rect {
    let height = n.min(area.height);
    area.height -= height;
    Rect::new(area.x, area.bottom(), area.width, height)
}

pub(super) fn take(area: &mut Rect, n: u16) -> Rect {
    let top = Rect::new(area.x, area.y, area.width, n.min(area.height));
    area.y += top.height;
    area.height -= top.height;
    top
}

pub(super) fn inset(mut area: Rect, n: u16) -> Rect {
    let n = n.min(area.width);
    area.x += n;
    area.width -= n;
    area
}

impl App {
    pub(super) fn header(&mut self, frame: &mut Frame, area: &mut Rect) {
        let pad = 1;
        if let Some(q) = &self.query {
            frame.render_widget(
                Line::from(format!("/ filter: {q}▏")).style(HINT),
                inset(take(area, 1), pad),
            );
        } else if self.page == Page::Advanced && area.height > 4 {
            self.file_row(frame, area);
            take(area, 1);
        }
    }

    fn file_row(&mut self, frame: &mut Frame, area: &mut Rect) {
        let path = format!(
            "Settings file: {}",
            clean(&self.store.path().display().to_string())
        );
        let label = "[ Open · o ]";
        let pad = 1;
        let room = area.width.saturating_sub(pad);
        let width = u16::try_from(path.width()).unwrap_or(u16::MAX);
        let n = u16::try_from(label.width()).unwrap_or_default();
        let p = Paragraph::new(path).wrap(Wrap { trim: false });
        let h = height(&p, room).min(area.height.saturating_sub(4)).max(1);
        let row = inset(take(area, h), pad);
        frame.render_widget(p, row);
        let mut button = if width.saturating_add(n + 2) <= room {
            inset(row, width + 2)
        } else {
            inset(take(area, 1), pad)
        };
        button.width = button.width.min(n);
        frame.render_widget(Line::from(label).style(HINT), button);
        self.hits.push((button, Hit::Open));
    }

    fn content_height(&self, area: Rect) -> u16 {
        let width = area.width;
        if self.doctor_open() {
            return self.doctor.rows(width);
        }
        if self.update_open() {
            return self.update.rows(width);
        }
        self.items(width)
            .0
            .into_iter()
            .map(|item| {
                u16::try_from(item.marked_lines(false, width).0.len())
                    .unwrap_or(u16::MAX)
                    .max(1)
            })
            .fold(0, u16::saturating_add)
    }

    pub(super) fn footer_rows(&mut self, frame: &mut Frame, area: &mut Rect) {
        self.footer_buttons(frame, area);
        let width = area.width.saturating_sub(2);
        let wrap = Wrap { trim: true };
        let keys = Paragraph::new(self.footer(usize::from(width)))
            .wrap(wrap)
            .style(HINT);
        let hints = height(&keys, width)
            .min(2)
            .min(area.height.saturating_sub(2));
        frame.render_widget(keys, bottom(area, hints).inner(Margin::new(1, 0)));
        let version = Line::from(crate::domain::display_version())
            .style(HINT)
            .right_aligned();
        frame.render_widget(version, bottom(area, 1).inner(Margin::new(1, 0)));
        let extra = self.feedback();
        if !extra.lines.is_empty() {
            let feedback = Paragraph::new(extra).wrap(wrap);
            let total = height(&feedback, width);
            let n = total.min(area.height.saturating_sub(1));
            let scroll = total.saturating_sub(n);
            frame.render_widget(
                feedback.scroll((scroll, 0)),
                bottom(area, n).inner(Margin::new(1, 0)),
            );
        }
    }

    pub(super) fn summary(&self, frame: &mut Frame, area: &mut Rect) {
        let pad = 1;
        let width = area.width.saturating_sub(pad);
        let text = self.details();
        let help = Paragraph::new(text.as_str()).wrap(Wrap { trim: true });
        let gap = u16::from(!text.is_empty() && area.height > 4);
        let details = if text.is_empty() {
            0
        } else {
            height(&help, width).min(area.height.saturating_sub(4))
        };
        let available = area.height.saturating_sub(details + gap);
        let room = if self.page == Page::Advanced || self.sidebar.picking() || self.doctor_open() {
            available
        } else {
            available.min(15)
        };
        let mut tail = *area;
        *area = take(&mut tail, room.min(self.content_height(*area)));
        if details > 0 {
            take(&mut tail, gap);
            frame.render_widget(help, inset(take(&mut tail, details), pad));
        }
    }

    fn footer_buttons(&mut self, frame: &mut Frame, area: &mut Rect) {
        if area.height < 2
            || !matches!(self.focus, super::super::Focus::Browse)
            || self.sidebar.picking()
        {
            return;
        }
        let row = bottom(area, 1);
        if self.doctor_open() && self.side == super::Side::Page {
            let pending = self.changes() > 0 || !self.draft.pending.is_empty();
            self.doctor.controls(frame, row, &mut self.hits, pending);
            return;
        }
        let label = if self.changes() > 0 {
            Some("a apply")
        } else if self.draft.pending.is_empty() {
            None
        } else {
            Some("a retry")
        };
        if self.update_open() && self.update.offered() {
            super::buttons::update(frame, row, &mut self.hits, label);
            return;
        }
        let (apply, close) = window::buttons(frame, row, label, "esc close", true);
        if let Some(rect) = apply {
            self.hits.push((rect, Hit::Apply));
        }
        self.hits.push((close, Hit::Close));
    }

    fn feedback(&self) -> ratatui::text::Text<'static> {
        let mut lines = vec![];
        if !self.notice.is_empty() {
            lines.push(Line::from(clean(&self.notice)).yellow());
        }
        if !self.error.is_empty() {
            lines.push(Line::from(clean(&self.error)).yellow());
        }
        if !self.draft.pending.is_empty() {
            lines.push(Line::from("Coordinator notification pending").yellow());
        }
        let n = self.changes();
        if n > 0 {
            let suffix = if n == 1 { "" } else { "s" };
            lines.push(Line::from(format!("{n} change{suffix} not applied")).yellow());
        }
        if matches!(self.focus, Focus::Close) {
            lines.push(Line::from(if n == 0 {
                "Retry before closing?"
            } else {
                "Apply changes before closing?"
            }));
        }
        lines.into()
    }
}
