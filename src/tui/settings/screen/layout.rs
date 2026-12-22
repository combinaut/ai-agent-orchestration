use super::{App, FOOTER, Frame, Hit, Line, Rect, Tab, height, paragraph};
use crate::tui::theme::clean;
use ratatui::{
    style::Stylize,
    widgets::{Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

pub(super) fn take(area: &mut Rect, n: u16) -> Rect {
    let top = Rect::new(area.x, area.y, area.width, n.min(area.height));
    area.y += top.height;
    area.height -= top.height;
    top
}

pub(in crate::tui::settings) fn inset(mut area: Rect, n: u16) -> Rect {
    let n = n.min(area.width);
    area.x += n;
    area.width -= n;
    area
}

pub(super) fn rule(frame: &mut Frame, area: &mut Rect) {
    frame.render_widget(
        Line::from("─".repeat(usize::from(area.width))),
        take(area, 1),
    );
}

impl App {
    pub(super) fn header(&mut self, frame: &mut Frame, area: &mut Rect) {
        if let Some(q) = &self.query {
            frame.render_widget(
                Line::from(format!("  / filter: {q}▏")).style(FOOTER),
                take(area, 1),
            );
        } else if self.tab == Tab::Advanced && area.height > 4 {
            self.file_row(frame, area);
            rule(frame, area);
        }
    }

    fn file_row(&mut self, frame: &mut Frame, area: &mut Rect) {
        let path = format!(
            "Settings file: {}",
            clean(&self.store.path().display().to_string())
        );
        let label = "[ Open in editor · o ]";
        let room = area.width.saturating_sub(2);
        let width = u16::try_from(path.width()).unwrap_or(u16::MAX);
        let n = u16::try_from(label.width()).unwrap_or_default();
        let p = Paragraph::new(path).wrap(Wrap { trim: false });
        let h = height(&p, room).min(area.height.saturating_sub(4)).max(1);
        let row = inset(take(area, h), 2);
        frame.render_widget(p, row);
        let mut button = if width.saturating_add(n + 2) <= room {
            inset(row, width + 2)
        } else {
            inset(take(area, 1), 2)
        };
        button.width = button.width.min(n);
        frame.render_widget(Line::from(label).style(FOOTER), button);
        self.hits.push((button, Hit::Open));
    }

    fn content_height(&self, width: u16) -> u16 {
        if self.doctor_open() {
            return self.doctor.rows(width);
        }
        if self.update_open() {
            return self.update.rows(width.saturating_sub(2));
        }
        self.items(width)
            .0
            .into_iter()
            .map(|item| height(&paragraph(item.line), width))
            .fold(0, u16::saturating_add)
    }

    pub(super) fn summary(&self, frame: &mut Frame, area: &mut Rect) {
        let wrap = Wrap { trim: true };
        let width = area.width.saturating_sub(2);
        let keys = Paragraph::new(self.footer()).wrap(wrap).style(FOOTER);
        let text = self.details();
        let has_help = !text.is_empty();
        let help = Paragraph::new(text).wrap(wrap);
        self.status_row(frame, area);
        let budget = area.height.saturating_sub(3);
        let hints = height(&keys, width).min(2).min(budget);
        let extra = self.feedback();
        let n = u16::try_from(extra.height()).unwrap_or_default();
        let spare = budget.saturating_sub(hints + n + 1);
        let details = if has_help {
            height(&help, width).min(spare)
        } else {
            0
        };
        let used = (1 + hints + details + n).min(budget);
        let room = area.height.saturating_sub(used);
        let mut tail = *area;
        *area = take(&mut tail, room.min(self.content_height(area.width)));
        rule(frame, &mut tail);
        frame.render_widget(help, inset(take(&mut tail, details), 2));

        frame.render_widget(extra, inset(take(&mut tail, n), 2));
        frame.render_widget(keys, inset(take(&mut tail, hints), 2));
    }

    fn status_row(&self, frame: &mut Frame, area: &mut Rect) {
        if area.height > 4 {
            area.height -= 1;
            let row = Rect::new(area.x, area.bottom(), area.width, 1);
            frame.render_widget(Paragraph::new(clean(&self.notice)).yellow(), inset(row, 2));
        }
    }
    fn feedback(&self) -> ratatui::text::Text<'static> {
        let mut lines = vec![];
        if !self.error.is_empty() {
            lines.push(Line::from(clean(&self.error)).yellow());
        }
        if !self.draft.pending.is_empty() {
            lines.push(Line::from("Coordinator notification pending").yellow());
        }
        let n = self.draft.edits.len();
        if n > 0 {
            let suffix = if n == 1 { "" } else { "s" };
            lines.push(Line::from(format!("{n} change{suffix} not applied")).yellow());
        }
        lines.into()
    }
}
