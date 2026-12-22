use super::{App, Frame, Stage, theme, widgets};
use ratatui::{
    layout::{
        Constraint::{Length, Min},
        Layout, Rect,
    },
    style::{Color, Stylize},
    text::Text,
    widgets::{Gauge, Paragraph},
};

pub(super) const LOGO: &str = "  ▄▀█ █   ▄▀█ █▀▀ █▀▀ █▄ █ ▀█▀
  █▀█ █   █▀█ █▄█ ██▄ █ ▀█  █

  █▀█ █▀█ █▀▀ █ █ █▀▀ █▀ ▀█▀ █▀█ ▄▀█ ▀█▀ █ █▀█ █▄ █
  █▄█ █▀▄ █▄▄ █▀█ ██▄ ▄█  █  █▀▄ █▀█  █  █ █▄█ █ ▀█

  one Coordinator · many architects · workers in panes you can watch";

impl App {
    pub(super) fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let hint = widgets::paragraph(theme::clean(&self.error).into()).fg(Color::Indexed(147));
        let keys = widgets::paragraph(self.keys().into()).style(theme::FOOTER);
        let info = if self.stage == Stage::Install {
            1
        } else if self.error.is_empty() {
            0
        } else {
            widgets::height(&hint, area.width)
        };
        let footer = widgets::height(&keys, area.width);
        let logo = Text::from(LOGO);
        let show = self.stage != Stage::Done
            && usize::from(area.width) >= logo.width()
            && area.height.saturating_sub(info + footer) >= 16;
        let [_, head, list, help, bottom] = Layout::vertical([
            Length(1),
            Length(if show { 8 } else { 0 }),
            Min(1),
            Length(info),
            Length(footer),
        ])
        .areas(area);
        if show {
            f.render_widget(Paragraph::new(logo).bold(), head);
        }
        if self.stage == Stage::Install {
            f.render_widget(self.gauge(), help);
        } else {
            f.render_widget(hint, help);
        }
        self.content(f, list, bottom, keys);
    }

    fn content(&mut self, f: &mut Frame, mut list: Rect, mut bottom: Rect, keys: Paragraph<'_>) {
        let plan = self.stage == Stage::Plan && self.undo != Some(true) && self.error.is_empty();
        if plan && list.height > 1 {
            list.height -= 1;
        }
        let end = self.list(f, list);
        if plan {
            bottom.y = bottom.y.min(end.saturating_add(1));
        }
        f.render_widget(keys, bottom);
    }

    fn gauge(&self) -> Gauge<'static> {
        let total: usize = self.groups.iter().map(|g| g.rows.len()).sum();
        let percent = u16::try_from(self.current * 100 / total.max(1))
            .unwrap_or(100)
            .min(100);
        Gauge::default().gauge_style(theme::ACTIVE).percent(percent)
    }
    fn list(&mut self, f: &mut Frame, area: Rect) -> u16 {
        self.hits.clear();
        let rows = self.rows();
        let options = self.options();
        let start = rows.len() - options;
        let selected = match self.stage {
            Stage::Install => rows.iter().position(|r| r.starts_with('●')).unwrap_or(0),
            Stage::Done => 0,
            _ if options > 0 => start + self.index,
            _ => rows.len().saturating_sub(1),
        };
        let lines = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut line = widgets::paragraph(format!("  {}", theme::clean(row)).into());
                if selected == i && options > 0 {
                    line = line.style(theme::SELECTED);
                } else if row.starts_with("? ") {
                    line = line.bold();
                } else if row.starts_with("  ") {
                    line = line.fg(Color::Indexed(147));
                } else if selected == i {
                    line = line.bold();
                }
                let height = widgets::height(&line, area.width);
                (line, height)
            })
            .collect();
        self.draw_lines(f, area, lines, selected, start)
    }
    fn draw_lines(
        &mut self,
        f: &mut Frame,
        area: Rect,
        lines: Vec<(Paragraph<'_>, u16)>,
        selected: usize,
        start: usize,
    ) -> u16 {
        let mut skip = lines
            .iter()
            .take(selected + 1)
            .fold(0u16, |n, (_, h)| n.saturating_add(*h))
            .saturating_sub(area.height);
        let mut y = area.y;
        for (i, (p, height)) in lines.into_iter().enumerate() {
            if skip >= height {
                skip -= height;
                continue;
            }
            let rect = Rect::new(
                area.x,
                y,
                area.width,
                (height - skip).min(area.bottom() - y),
            );
            f.render_widget(p.scroll((skip, 0)), rect);
            if i >= start {
                self.hits.push((rect, i - start));
            }
            y = rect.bottom();
            skip = 0;
            if y >= area.bottom() {
                break;
            }
        }
        y
    }
}
