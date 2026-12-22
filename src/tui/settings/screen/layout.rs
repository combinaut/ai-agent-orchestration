use super::{App, FOOTER, Frame, Hit, Line, Rect, Tab, height, paragraph};
use crate::tui::theme::clean;
use ratatui::{
    style::Stylize,
    widgets::{Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

pub(super) fn padded(area: Rect) -> Rect {
    area.inner(ratatui::layout::Margin::new(1, 0))
}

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

fn inset(mut area: Rect, n: u16) -> Rect {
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
                Line::from(format!("/ filter: {q}▏")).style(FOOTER),
                padded(take(area, 1)),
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
        let row = padded(take(area, h));
        frame.render_widget(p, row);
        let mut button = if width.saturating_add(n + 2) <= room {
            inset(row, width + 2)
        } else {
            padded(take(area, 1))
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
            return self.update.rows(width);
        }
        self.items(width)
            .0
            .into_iter()
            .map(|item| height(&paragraph(item.line), width))
            .fold(0, u16::saturating_add)
    }

    pub(super) fn footer_rows(&self, frame: &mut Frame, area: &mut Rect) {
        let width = padded(*area).width;
        let wrap = Wrap { trim: true };
        let keys = Paragraph::new(self.footer()).wrap(wrap).style(FOOTER);
        let hints = height(&keys, width)
            .min(2)
            .min(area.height.saturating_sub(2));
        frame.render_widget(keys, padded(bottom(area, hints)));
        if hints > 0 {
            rule(frame, &mut bottom(area, 1));
        }
        let extra = self.feedback();
        if !extra.lines.is_empty() {
            let feedback = Paragraph::new(extra).wrap(wrap);
            let total = height(&feedback, width);
            let n = total.min(area.height.saturating_sub(1));
            let scroll = total.saturating_sub(n);
            frame.render_widget(feedback.scroll((scroll, 0)), padded(bottom(area, n)));
        }
    }

    pub(super) fn summary(&self, frame: &mut Frame, area: &mut Rect) {
        let width = padded(*area).width;
        let text = self.details();
        let help = Paragraph::new(text.as_str()).wrap(Wrap { trim: true });
        let details = if text.is_empty() {
            0
        } else {
            height(&help, width).min(area.height.saturating_sub(4))
        };
        let room = area.height.saturating_sub(details + u16::from(details > 0));
        let mut tail = *area;
        *area = padded(take(&mut tail, room.min(self.content_height(width))));
        if details > 0 {
            rule(frame, &mut tail);
            frame.render_widget(help, padded(take(&mut tail, details)));
        }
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
        let n = self.draft.edits.len();
        if n > 0 {
            let suffix = if n == 1 { "" } else { "s" };
            lines.push(Line::from(format!("{n} change{suffix} not applied · a Apply")).yellow());
        }
        lines.into()
    }
}
