use super::{Body, Hit, Item, Key, Line, Mode, Span, Style, printable, theme, wrap};
use ratatui::style::Color;
use unicode_width::UnicodeWidthStr;

impl Body {
    pub(super) fn controls(&mut self, i: usize, item: &Item, selected: bool) {
        let mut line = Line::default();
        for (key, label) in buttons(item) {
            let text = if selected {
                format!(" [{key}] {label} ")
            } else {
                format!("  {label}  ")
            };
            let width = text.width();
            if line.width() > 0 && line.width() + width > self.width {
                self.lines.push(line);
                line = Line::default();
            }
            let style = button_style(key, selected);
            let hit = Hit::Act(i, Key::Char(key));
            if width > self.width {
                self.text(&text, hit, style);
                continue;
            }
            self.hits.push((self.lines.len(), line.width(), width, hit));
            line.push_span(Span::styled(text, style));
            line.push_span(" ");
        }
        if line.width() > 0 {
            self.lines.push(line);
        }
    }

    pub(super) fn editor(&mut self, mode: &Mode) {
        match mode {
            Mode::Answer(e) if e.options.is_empty() => self.field("Answer", &e.entry),
            Mode::Answer(e) => {
                self.lines.push("Answer:".into());
                for (key, label) in ('1'..='9').zip(&e.options) {
                    self.choice(key, &printable(label));
                }
                self.choice('t', "Type answer");
            }
            Mode::Remind(_, None) => {
                self.lines.push("Remind me in:".into());
                for (key, label) in [
                    ('1', "15m"),
                    ('2', "1h"),
                    ('3', "2h"),
                    ('4', "4h"),
                    ('5', "tomorrow 9:00"),
                    ('t', "type"),
                ] {
                    self.choice(key, label);
                }
            }
            Mode::Remind(_, Some(text)) => self.field("Remind in (30m, 3h)", text),
            Mode::List => {}
        }
    }
    fn choice(&mut self, key: char, label: &str) {
        self.text(
            &format!("[{key}] {label}"),
            Hit::Edit(Key::Char(key)),
            theme::SELECTED,
        );
    }
    fn field(&mut self, label: &str, value: &str) {
        let text = format!("{label}: {value}▏");
        let lines = wrap(&text, self.width);
        self.lines.extend(
            lines
                .iter()
                .skip(lines.len().saturating_sub(4))
                .map(|s| Line::styled((*s).to_owned(), theme::SELECTED)),
        );
    }
}

fn buttons(item: &Item) -> Vec<(char, &'static str)> {
    if item.queued {
        vec![('c', "Cancel answer")]
    } else {
        vec![
            ('d', "Dismiss"),
            (
                'r',
                if item.later {
                    "Cancel reminder"
                } else {
                    "Reminder"
                },
            ),
            ('a', "Answer"),
        ]
    }
}
fn button_style(key: char, selected: bool) -> Style {
    let color = match key {
        'a' => 80,
        'd' => 174,
        _ => 214,
    };
    if selected {
        Style::new().bg(Color::Indexed(color)).fg(Color::Black)
    } else {
        theme::FOOTER
    }
}

#[test]
fn every_wrapped_line_selects_the_same_choice() {
    let mut body = Body {
        width: 8,
        lines: vec![],
        hits: vec![],
    };
    body.choice('1', &"界".repeat(100));
    body.choice('2', "last");
    assert!(body.lines.len() > 20);
    assert!(body.lines.iter().all(|l| l.width() <= 8));
    assert_eq!(body.lines.len(), body.hits.len());
    assert!(matches!(
        body.hits.pop().unwrap().3,
        Hit::Edit(Key::Char('2'))
    ));
    assert!(
        body.hits
            .iter()
            .all(|h| matches!(h.3, Hit::Edit(Key::Char('1'))))
    );
}
