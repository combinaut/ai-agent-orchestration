use super::{
    App,
    limits::{age, shade},
};
use crate::{
    Provider,
    external::{popup::now, usage::alert::avoided},
    tui::{
        readings::{date, name},
        theme,
    },
};
use ratatui::{
    Frame,
    style::Color,
    text::{Line, Span},
    widgets::Paragraph,
};

impl App {
    fn label(&self, p: Provider) -> String {
        if !self.appearance.icons {
            return name(p).into();
        }
        let icon = match p {
            Provider::Claude => '\u{102000}',
            Provider::Codex => '\u{10200f}',
            Provider::Gemini => '\u{10200e}',
        };
        format!("{icon} {}", name(p))
    }

    pub(super) fn tabs(&self) -> Line<'static> {
        let active = if self.appearance.color {
            theme::ACTIVE
        } else {
            ratatui::style::Style::default()
        };
        let mut tabs = vec![Span::raw(" ")];
        for (index, p) in [
            None,
            Some(Provider::Claude),
            Some(Provider::Codex),
            Some(Provider::Gemini),
        ]
        .into_iter()
        .enumerate()
        {
            let label = p.map_or_else(|| "Overview".into(), |p| self.label(p));
            let tab = if index == self.tab {
                Span::styled(format!("[{label}]"), active)
            } else {
                self.styled(format!(" {label} "), p.map_or(Color::DarkGray, shade))
            };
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
        let mut lines = self.heading(p, now, stamp, loading);
        for row in rows {
            lines.extend(self.limit(p, &row, now, loading, false));
            if p == Provider::Claude && row.label == "Weekly" {
                lines.extend(
                    snapshot
                        .scoped
                        .iter()
                        .flat_map(|w| self.limit(p, w, now, false, true)),
                );
            }
        }
        lines.extend(self.details(p, width));
        lines
    }

    pub(super) fn paint(&mut self, f: &mut Frame) {
        let area = f.area();
        let width = usize::from(area.width);
        let divider = Line::from(self.styled("─".repeat(width), Color::DarkGray));
        let hint = if self.pending.is_some() {
            " AI usage   ←→/1–4 tab · ↑↓ scroll · q close"
        } else {
            " AI usage   ←→/1–4 tab · ↑↓ scroll · r refresh · q close"
        };
        let mut lines = vec![Line::from(hint), self.tabs(), divider.clone()];
        let body = self.body(width, &divider);
        let room = usize::from(area.height.saturating_sub(3));
        self.page = room;
        self.scroll = self.scroll.min(body.len().saturating_sub(room));
        lines.extend(body.into_iter().skip(self.scroll).take(room));
        f.render_widget(Paragraph::new(lines), area);
    }
    fn heading(
        &self,
        p: Provider,
        now: f64,
        stamp: Option<f64>,
        loading: bool,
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
        let title = self.styled(format!(" {}  ", self.label(p)), shade(p));
        let mut lines = vec![Line::from(vec![title, self.styled(notes, Color::DarkGray)])];
        if !overview && let Some(email) = account.and_then(|a| a.email.as_ref()) {
            lines.push(format!("  Account    {email}").into());
        }
        lines
    }
    fn body(&self, width: usize, divider: &Line<'static>) -> Vec<Line<'static>> {
        let mut body = vec![];
        let time = now();
        if self.tab == 0 {
            for (p, until) in avoided(&self.paths.orch.state("quota").join("quota-popup.json")) {
                body.push(
                    format!(
                        " New workers avoid {} until {}",
                        name(p),
                        date(until, "%a %H:%M")
                    )
                    .into(),
                );
            }
            for p in Provider::ALL {
                body.extend(self.section(p, time, width));
                body.push(divider.clone());
            }
            body.pop();
        } else {
            body = self.section(Provider::ALL[self.tab - 1], time, width);
        }
        if !self.error.is_empty() {
            body.insert(0, self.styled(theme::clean(&self.error), Color::Red).into());
        }
        body
    }
}
