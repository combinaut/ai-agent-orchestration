use super::{App, Frame, Page, theme, widgets};
use ratatui::{
    layout::{
        Constraint::{Length, Min},
        Layout, Rect,
    },
    style::{Color, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{Gauge, Paragraph},
};

pub(super) const LOGO: &str = "  ▄▀█ █   ▄▀█ █▀▀ █▀▀ █▄ █ ▀█▀
  █▀█ █   █▀█ █▄█ ██▄ █ ▀█  █

  █▀█ █▀█ █▀▀ █ █ █▀▀ █▀ ▀█▀ █▀█ ▄▀█ ▀█▀ █ █▀█ █▄ █
  █▄█ █▀▄ █▄▄ █▀█ ██▄ ▄█  █  █▀▄ █▀█  █  █ █▄█ █ ▀█

  one Coordinator · many architects · workers in panes you can watch";

impl App {
    fn title(&self, area: Rect) -> Paragraph<'static> {
        let heading = self.heading();
        if self.page != Page::Check || usize::from(area.width) < Text::from(LOGO).width() {
            return widgets::paragraph(heading.into()).bold();
        }
        let rows = self.rows().len() + LOGO.lines().count() + 9;
        if usize::from(area.height) < rows {
            return widgets::paragraph(heading.into()).bold();
        }
        Paragraph::new(format!("{LOGO}\n\n{heading}")).bold()
    }

    fn top(&self) -> Line<'static> {
        let selected = match self.page {
            Page::Check => 0,
            Page::Tools | Page::Models(_) => 1,
            Page::Settings => 2,
            Page::Plan => 3,
            _ => 4,
        };
        let mut top = Line::from(Span::styled(" orch setup  ", Style::default().bold()));
        for (i, name) in ["1 Check", "2 AI tools", "3 Settings", "4 Plan", "5 Install"]
            .into_iter()
            .enumerate()
        {
            if i != 0 {
                top.push_span(" · ");
            }
            top.push_span(if i == selected {
                Span::styled(name, theme::ACTIVE)
            } else {
                Span::raw(name)
            });
        }
        top
    }

    pub(super) fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let top = widgets::paragraph(self.top());
        let hint = widgets::paragraph(theme::clean(self.hint()).into()).fg(Color::Indexed(147));
        let title = self.title(area);
        let h = |p: &Paragraph| widgets::height(p, area.width);
        let [bar, _, head, _, list, info, keys] = Layout::vertical([
            Length(h(&top)),
            Length(1),
            Length(h(&title)),
            Length(1),
            Min(1),
            Length(h(&hint)),
            Length(self.navigation_height()),
        ])
        .areas(area);
        f.render_widget(top, bar);
        f.render_widget(title, head);
        self.list(f, list);
        if self.page == Page::Install {
            let total: usize = self.groups.iter().map(|g| g.rows.len()).sum();
            let percent = u16::try_from(self.current * 100 / total.max(1))
                .unwrap_or(100)
                .min(100);
            f.render_widget(
                Gauge::default().gauge_style(theme::ACTIVE).percent(percent),
                info,
            );
        } else {
            f.render_widget(hint, info);
        }
        self.navigation(f, keys);
    }

    fn list(&mut self, f: &mut Frame, area: Rect) {
        self.hits.clear();
        let rows = self.rows();
        let selected = if self.page == Page::Install {
            rows.iter().position(|r| r.starts_with('●')).unwrap_or(0)
        } else {
            self.index
        };
        let lines: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(n, row)| {
                let active = self.len() > 0 && n == selected;
                let prefix = if active { "› " } else { "  " };
                let mut p = widgets::paragraph(format!("{prefix}{}", theme::clean(row)).into());
                if active {
                    p = p.style(theme::SELECTED);
                }
                let height = widgets::height(&p, area.width);
                (p, height)
            })
            .collect();
        self.draw_lines(f, area, lines, selected);
    }
    fn draw_lines(
        &mut self,
        f: &mut Frame,
        area: Rect,
        lines: Vec<(Paragraph<'_>, u16)>,
        selected: usize,
    ) {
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
            if self.len() > 0 {
                self.hits.push((rect, i));
            }
            y = rect.bottom();
            skip = 0;
            if y >= area.bottom() {
                break;
            }
        }
    }
}
