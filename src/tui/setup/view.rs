use super::{App, Frame, Stage, theme, widgets};
use ratatui::{
    layout::{
        Constraint::{Length, Min},
        Layout, Rect,
    },
    style::{Color, Stylize},
    text::Text,
    widgets::{Gauge, List, ListItem, Paragraph},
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
        let keys = self.footer();
        let info = if self.stage == Stage::Install {
            1
        } else if self.error.is_empty() {
            0
        } else {
            widgets::height(&hint, area.width)
        };
        let footer = widgets::height(&keys, area.width);
        let (logo, logo_h) = self.logo(area, info + footer);
        let [_, head, list, help, bottom] = Layout::vertical([
            Length(1),
            Length(logo_h),
            Min(1),
            Length(info),
            Length(footer),
        ])
        .areas(area);
        if logo_h > 0 {
            f.render_widget(Paragraph::new(logo).bold(), head);
        }
        if self.stage == Stage::Install {
            f.render_widget(self.gauge(), help);
        } else {
            f.render_widget(hint, help);
        }
        self.content(f, list, bottom, keys);
    }

    fn logo(&self, area: Rect, used: u16) -> (Text<'static>, u16) {
        let text = if self.stage == Stage::Done {
            LOGO.rsplit_once("\n\n").map_or(LOGO, |(art, _)| art)
        } else {
            LOGO
        };
        let logo = Text::from(text);
        let show =
            usize::from(area.width) >= logo.width() && area.height.saturating_sub(used) >= 16;
        let height = if !show {
            0
        } else if self.stage == Stage::Done {
            6
        } else {
            8
        };
        (logo, height)
    }

    fn footer(&self) -> Paragraph<'static> {
        let raw = self.keys();
        let text = if raw.is_empty() {
            String::new()
        } else {
            format!("  {raw}")
        };
        widgets::paragraph(text.into()).style(theme::FOOTER)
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
            _ => start.saturating_sub(1),
        };
        let list_h = u16::try_from(options)
            .unwrap_or(u16::MAX)
            .min(area.height.saturating_sub(2));
        let top_area = Rect {
            height: area.height.saturating_sub(list_h),
            ..area
        };
        let lines = rows[..start]
            .iter()
            .enumerate()
            .map(|(i, row)| format_line(row, selected == i, area.width))
            .collect();
        let y = draw_lines(f, top_area, lines, selected);
        if options == 0 {
            return y;
        }
        let opt_area = Rect::new(area.x, y, area.width, area.bottom().saturating_sub(y));
        self.draw_options(f, opt_area, &rows[start..]);
        opt_area.bottom()
    }

    fn draw_options(&mut self, f: &mut Frame, mut area: Rect, options: &[String]) {
        let pad = !matches!(self.active(), Some(super::Question::Model(..)));
        let indent = u16::from(!pad) * 4;
        area = Rect::new(
            area.x.saturating_add(indent),
            area.y,
            area.width.saturating_sub(indent),
            area.height,
        );
        let prefix = if pad { "  " } else { "" };
        let items: Vec<ListItem<'_>> = options
            .iter()
            .map(|r| ListItem::new(format!("{prefix}{}", theme::clean(r))))
            .collect();
        f.render_stateful_widget(
            List::new(items).highlight_style(theme::SELECTED),
            area,
            &mut self.list,
        );
        for (row, idx) in (self.list.offset()..options.len())
            .take(usize::from(area.height))
            .enumerate()
        {
            let y = area.y + u16::try_from(row).unwrap_or(0);
            self.hits.push((Rect::new(area.x, y, area.width, 1), idx));
        }
    }
}

fn draw_lines(f: &mut Frame, area: Rect, lines: Vec<(Paragraph<'_>, u16)>, selected: usize) -> u16 {
    let mut skip = lines
        .iter()
        .take(selected + 1)
        .fold(0u16, |n, (_, h)| n.saturating_add(*h))
        .saturating_sub(area.height);
    let mut y = area.y;
    for (p, height) in lines {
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
        y = rect.bottom();
        skip = 0;
        if y >= area.bottom() {
            break;
        }
    }
    y
}

fn format_line(row: &str, is_selected: bool, width: u16) -> (Paragraph<'_>, u16) {
    let mut line = widgets::paragraph(format!("  {}", theme::clean(row)).into());
    if row.starts_with("? ") {
        line = line.bold();
    } else if row.starts_with("  ") {
        line = line.fg(Color::Indexed(147));
    } else if is_selected {
        line = line.bold();
    }
    let height = widgets::height(&line, width);
    (line, height)
}
