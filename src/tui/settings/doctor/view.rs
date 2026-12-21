use super::{Mode, Panel};
use crate::{
    domain::doctor::command,
    tui::{theme::clean, widgets::height},
};
use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Paragraph, Wrap},
};

impl Panel {
    pub(in crate::tui::settings) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let lines = match self.mode {
            Mode::Overview => self.results(),
            Mode::Models => self.models(),
            Mode::Preview => self.preview(),
            Mode::Log if self.log.is_empty() => vec!["Waiting for tool output…".into()],
            Mode::Log => self.log.lines().map(clean).collect(),
        };
        let p = Paragraph::new(lines.join("\n")).wrap(Wrap { trim: false });
        let end = height(&p, area.width).saturating_sub(area.height);
        self.scroll = self.scroll.min(end);
        if self.mode == Mode::Models {
            let top = lines
                .iter()
                .take(self.index + 2)
                .map(|s| {
                    height(
                        &Paragraph::new(s.as_str()).wrap(Wrap { trim: false }),
                        area.width,
                    )
                })
                .fold(0u16, u16::saturating_add);
            self.scroll = top.saturating_add(1).saturating_sub(area.height).min(end);
        }
        frame.render_widget(p.scroll((self.scroll, 0)), area);
    }
    fn results(&self) -> Vec<String> {
        let mut lines = vec![];
        for c in &self.checks {
            lines.push(c.line());
            if !c.result.command.is_empty() {
                lines.push(format!("    {}", clean(&command(&c.result.command))));
            }
        }
        if self.job.is_some() || lines.is_empty() {
            lines.push(
                if self.asking {
                    "Asking Claude…"
                } else {
                    "Checking…"
                }
                .into(),
            );
        }
        if !self.advice.is_empty() {
            lines.extend([String::new(), "AI suggestions".into()]);
            lines.extend(self.advice.lines().map(clean));
        }
        lines
    }
    fn models(&self) -> Vec<String> {
        let mut lines = vec!["Choose one model change:".into(), String::new()];
        lines.extend(self.changes().enumerate().map(|(n, c)| {
            let prefix = if n == self.index { "> " } else { "  " };
            clean(&format!("{prefix}{}: {} → {}", c.key, c.current, c.model))
        }));
        lines
    }
    fn preview(&self) -> Vec<String> {
        let mut lines = vec![
            "Run all pending tool updates in this order:".into(),
            String::new(),
        ];
        for cmd in self.commands() {
            lines.push(format!("$ {}", clean(&command(cmd))));
            if cmd.iter().any(|s| s == "--handoff") {
                let status = self
                    .checks
                    .iter()
                    .find(|c| c.name == "Herdr" && c.result.ok)
                    .map_or("Agents may be live.", |c| &c.result.message);
                lines.push(format!("Herdr will hand off the running session. {status}"));
            }
        }
        lines
    }
    pub(in crate::tui::settings) fn hint(&self) -> String {
        match self.mode {
            Mode::Preview => "Enter run all · Esc back · ↑↓ scroll".into(),
            Mode::Models => "↑↓ choose · Enter confirm · Esc back".into(),
            Mode::Log => "↑↓ scroll · Esc back".into(),
            Mode::Overview => {
                let mut actions = vec![];
                if self.ai {
                    actions.push("i Ask AI");
                }
                if self.changes().next().is_some() {
                    actions.push("m models");
                }
                if self.commands().next().is_some() {
                    actions.push("u preview updates");
                }
                if !self.log.is_empty() {
                    actions.push("l update log");
                }
                actions.extend(["a Apply", "↑↓ scroll", "←→ tabs", "q close"]);
                actions.join(" · ")
            }
        }
    }
}
