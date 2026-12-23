use super::{
    readings::{date, duration, name},
    theme,
    window::{self, Panel},
};
use crate::{
    Provider, Response,
    external::{popup::now, usage::alert::Alert},
    paths::Paths,
};
use crossterm::event::{Event, KeyCode as Key, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::{io, process::ExitCode};

struct App {
    alert: Alert,
    hits: Vec<(Rect, Response)>,
    error: String,
    suggestion: Option<Provider>,
}

pub(crate) fn run() -> io::Result<ExitCode> {
    let path = Paths::from_env().map_err(io::Error::other)?.quota();
    let Some(alert) = Alert::current(path) else {
        return Ok(ExitCode::SUCCESS);
    };
    window::show(
        "quota",
        &mut App {
            suggestion: alert.suggestion(),
            alert,
            hits: vec![],
            error: String::new(),
        },
    )
}

impl App {
    fn lines(&self) -> Vec<Line<'static>> {
        let data = &self.alert.data;
        let provider = Provider::ALL
            .into_iter()
            .find(|p| data["provider"] == p.name())
            .map_or("unknown", name);
        let label = theme::clean(data["label"].as_str().unwrap_or_default());
        let number = |k: &str| data[k].as_f64().unwrap_or_default();
        let left = number("left");
        let time = now();
        let remaining = number("remaining") - (time - number("at"));
        let pace = if remaining > 0. {
            format!("runs out in {}", duration(remaining))
        } else {
            "already out".into()
        };
        let reset = self.alert.reset;
        let mut lines = vec![
            Line::from(format!("{provider} · {label} · {left:.1}% left")).bold(),
            Line::default(),
            format!(
                "At this pace, {pace}. Resets in {}.",
                duration(reset - time)
            )
            .into(),
        ];
        if let Some(target) = self.suggestion {
            lines.push(format!("Suggestion: new workers use {} instead of {provider} until {provider} resets ({}).",name(target),date(reset,"%a %H:%M")).into());
        }
        if !self.error.is_empty() {
            lines.push(Line::from(self.error.clone()).red());
        }
        lines
    }
    fn choose(&self, event: &Event) -> Option<Response> {
        if let Event::Mouse(m) = event
            && m.kind == MouseEventKind::Down(MouseButton::Left)
        {
            return self
                .hits
                .iter()
                .find(|(r, _)| r.contains(Position::new(m.column, m.row)))
                .map(|(_, a)| *a);
        }
        match window::key(event)? {
            Key::Char('i' | '\x03') | Key::Esc => Some(Response::Dismiss),
            Key::Char('r') => Some(Response::Remind),
            Key::Char('a') if self.suggestion.is_some() => Some(Response::Apply),
            _ => None,
        }
    }
}

impl Panel for App {
    fn ready(&mut self) -> io::Result<bool> {
        self.alert.update(None)
    }
    fn tick(&mut self) -> bool {
        self.suggestion = self.alert.suggestion();
        now() >= self.alert.reset || self.alert.lost()
    }
    fn event(&mut self, e: &Event) -> bool {
        let Some(action) = self.choose(e) else {
            return false;
        };
        match self.alert.update(Some(action)) {
            Ok(done) => done || action != Response::Apply,
            Err(err) => {
                self.error = err.to_string();
                false
            }
        }
    }
    fn draw(&mut self, f: &mut Frame) {
        self.hits.clear();
        let area = window::content_area(f.area());
        if area.is_empty() {
            return;
        }
        let buttons = [
            ("[a] Apply until reset", Response::Apply),
            ("[r] Remind in 1 hour", Response::Remind),
            ("[i] Ignore", Response::Dismiss),
        ];
        let controls = &buttons[usize::from(self.suggestion.is_none())..];
        let text = Paragraph::new(self.lines()).wrap(Wrap { trim: false });
        let height = u16::try_from(text.line_count(area.width) + 1)
            .unwrap_or(u16::MAX)
            .min(
                area.height
                    .saturating_sub(u16::try_from(controls.len()).unwrap_or_default()),
            );
        f.render_widget(text, Rect { height, ..area });
        self.buttons(f, area, height, controls);
    }
}
impl App {
    fn buttons(&mut self, f: &mut Frame, area: Rect, height: u16, controls: &[(&str, Response)]) {
        let (mut x, mut y) = (0, height);
        for &(label, action) in controls {
            let width = u16::try_from(label.len())
                .unwrap_or_default()
                .min(area.width);
            if x + width > area.width {
                x = 0;
                y += 1;
            }
            if y >= area.height {
                break;
            }
            let rect = Rect::new(area.x + x, area.y + y, width, 1);
            self.hits.push((rect, action));
            f.render_widget(
                Line::styled(
                    label,
                    if action == Response::Apply {
                        theme::ACTIVE
                    } else {
                        theme::SELECTED
                    },
                ),
                rect,
            );
            x += width + 1;
        }
    }
}
