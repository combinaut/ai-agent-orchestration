use super::{App, Frame, Hit, Line, Mode, Paragraph, Rect, cell, theme, window};
use ratatui::style::Stylize;

impl App {
    pub(super) fn footer(&self) -> String {
        let mut hints = vec![];
        if !matches!(self.mode, Mode::List) {
            match &self.mode {
                _ if self.gone => {}
                Mode::Answer(e) if e.options.is_empty() => hints.push("Enter sends"),
                Mode::Remind(_, Some(_)) => hints.push("Enter ok"),
                _ => hints.push("PgUp/PgDn scroll"),
            }
            hints.push("Esc cancels");
            return hints.join(" · ");
        }
        let Some(item) = self.items.get(self.index) else {
            return String::new();
        };
        hints.push("↑↓ or 1-9 select");
        if item.queued {
            hints.push("c cancel an answer not delivered yet");
        } else if item.row.in_pane() {
            hints.push("Enter focus");
        } else {
            hints.push("d dismiss");
            hints.push(["r reminder", "r cancel reminder"][usize::from(item.later)]);
            if item.row.answerable() {
                hints.push("a answer selected item");
            }
            hints.push("Enter focus");
        }
        hints.join(" · ")
    }

    fn close_row(&mut self, f: &mut Frame, mut area: Rect) -> Rect {
        if matches!(self.mode, Mode::List) && area.height > 1 {
            area.height -= 1;
            let row = Rect::new(area.x, area.bottom(), area.width, 1);
            let (_, close) = window::buttons(f, row, None, "esc close", true);
            self.hits.push((close, Hit::Close));
        }
        area
    }

    pub(super) fn bottom(&mut self, f: &mut Frame, area: Rect) -> u16 {
        let area = window::text_area(self.close_row(f, area));
        let mut lines = vec![];
        let toggle = self.hidden > 0 && matches!(self.mode, Mode::List);
        if toggle {
            let verb = if self.show { "hide" } else { "show" };
            lines.push(Line::styled(
                format!("[s] {verb} reminders ({})", self.hidden),
                theme::active(),
            ));
        }
        lines.extend(crate::tui::widgets::wrap::wrap_indented(
            &Line::default(),
            Line::styled(self.footer(), theme::HINT),
            0,
            area.width,
        ));
        if !self.status.is_empty() {
            lines.push(Line::from(theme::clean(&self.status)).yellow());
        }
        let height = cell(lines.len()).min(area.height.saturating_sub(3));
        let y = area.bottom() - height;
        if toggle {
            self.hits.push((
                Rect::new(area.x, y, cell(lines[0].width()).min(area.width), 1),
                Hit::Show,
            ));
        }
        f.render_widget(
            Paragraph::new(lines),
            Rect::new(area.x, y, area.width, height),
        );
        y
    }
}
