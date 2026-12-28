use super::{
    App,
    pace::{age, shade},
};
use crate::{
    Provider,
    external::{popup::now, usage::alert::avoided},
    tui::{
        readings::{date, name},
        sidebar::icons::provider_glyph,
        theme, window,
    },
};
use ratatui::{
    Frame,
    style::{Color, Stylize},
    text::{Line, Span},
    widgets::Paragraph,
};

impl App {
    fn label(&self, p: Provider) -> String {
        if !self.appearance.icons {
            return name(p).into();
        }
        format!("{} {}", provider_glyph(p), name(p))
    }

    pub(super) fn tabs(&self) -> Line<'static> {
        let mut tabs = Vec::new();
        for (index, p) in std::iter::once(None)
            .chain(self.providers.iter().copied().map(Some))
            .enumerate()
        {
            let label = p.map_or_else(|| "Overview".into(), |p| self.label(p));
            let mut tab = window::tab(&label, index == self.tab, self.appearance.color);
            if let Some(p) = p.filter(|_| self.appearance.color && index != self.tab) {
                tab = tab.fg(shade(p));
            }
            tabs.extend([tab, Span::raw(" ")]);
        }
        tabs.into()
    }

    fn section(&self, p: Provider, now: f64, width: usize) -> Vec<Line<'static>> {
        let snapshot = &self.data.snapshot;
        let overview = self.tab == 0;
        let rows = snapshot.rows(p, overview);
        let stamp = rows
            .iter()
            .filter_map(|w| w.observed)
            .max_by(f64::total_cmp);
        let loading = self.first && stamp.is_none();
        let mut lines = self.heading(p, now, stamp, loading, width);
        for row in rows {
            lines.extend(self.limit(p, &row, now, loading, false, width));
            if p == Provider::Claude && row.label == crate::domain::usage::WEEKLY {
                lines.extend(
                    snapshot
                        .scoped
                        .iter()
                        .flat_map(|w| self.limit(p, w, now, false, true, width)),
                );
            }
        }
        lines.extend(self.details(p, width));
        lines
    }

    pub(super) fn paint(&mut self, f: &mut Frame) {
        let mut area = f.area();
        self.close = ratatui::layout::Rect::ZERO;
        if area.height < 4 {
            return;
        }
        f.render_widget(self.tabs(), ratatui::layout::Rect { height: 1, ..area });
        area.y += 1;
        window::divider(f, ratatui::layout::Rect { height: 1, ..area });
        area.y += 1;
        area.height -= 4;
        let content = window::text_area(area);
        let lines = self.body(usize::from(content.width));
        self.page = usize::from(area.height);
        self.scroll = self.scroll.min(lines.len().saturating_sub(self.page));
        let offset = u16::try_from(self.scroll).unwrap_or(u16::MAX);
        f.render_widget(Paragraph::new(lines).scroll((offset, 0)), content);
        self.controls(f, area);
    }

    fn controls(&mut self, frame: &mut Frame, body: ratatui::layout::Rect) {
        let mut row = ratatui::layout::Rect::new(body.x, body.bottom(), body.width, 1);
        let hint = if self.pending.is_some() {
            "←→ tab  ↑↓ scroll"
        } else {
            "←→ tab  ↑↓ scroll  r refresh"
        };
        frame.render_widget(Line::from(hint), window::text_area(row));
        row.y += 1;
        let (_, close) = window::buttons(frame, row, None, "esc close", self.appearance.color);
        self.close = close;
    }

    fn heading(
        &self,
        p: Provider,
        now: f64,
        stamp: Option<f64>,
        loading: bool,
        width: usize,
    ) -> Vec<Line<'static>> {
        let snapshot = &self.data.snapshot;
        let overview = self.tab == 0;
        let refreshing = self.pending.is_some() && (p != Provider::Gemini || self.gemini);
        let note = if loading || refreshing {
            Some("refreshing…".into())
        } else {
            stamp.map(|s| age(s, now))
        };
        let account = match p {
            Provider::Claude => Some(&snapshot.claude),
            Provider::Codex => Some(&snapshot.codex),
            Provider::Gemini => None,
        };
        let notes = [account.and_then(|a| a.plan), note.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        let title = self.styled(self.label(p), shade(p)).bold();
        let mut lines = vec![Line::from(title)];
        if !notes.is_empty() {
            lines.push(Line::from(notes));
        }
        if !overview && let Some(email) = account.and_then(|a| a.email.as_ref()) {
            lines.extend(crate::tui::widgets::wrap::wrap_pair(
                "  ",
                "Account".into(),
                13,
                email.clone().into(),
                u16::try_from(width).unwrap_or(u16::MAX),
            ));
        }
        lines
    }
    fn body(&self, width: usize) -> Vec<Line<'static>> {
        let w = u16::try_from(width).unwrap_or(u16::MAX);
        let mut body = vec![];
        let time = now();
        if self.tab == 0 {
            for (p, until) in avoided(&self.paths.quota(), &self.providers) {
                body.extend(crate::tui::widgets::wrap::wrap_after_prefix(
                    format!(
                        "New workers avoid {} until {}",
                        name(p),
                        date(until, "%a %H:%M")
                    )
                    .into(),
                    0,
                    w,
                ));
            }
            for &p in &self.providers {
                body.extend(self.section(p, time, width));
                body.push(Line::default());
            }
            body.pop();
        } else {
            body = self.section(self.providers[self.tab - 1], time, width);
        }
        if !self.error.is_empty() {
            body.insert(0, self.styled(theme::clean(&self.error), Color::Red).into());
        }
        body
    }
}
