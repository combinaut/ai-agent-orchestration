use super::{Body, Hit, Item, Key, Line, Mode, Span, Style, printable, theme};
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
        let prefix = Line::styled(format!("[{key}] "), theme::active());
        let indent = if self.width > 4 { 4 } else { 0 };
        self.push_wrapped(
            &prefix,
            label,
            indent,
            Hit::Edit(Key::Char(key)),
            theme::active(),
        );
    }
    fn field(&mut self, label: &str, value: &str) {
        let prefix = Line::styled(format!("{label}: "), theme::active());
        let indent = if label.width() + 6 < self.width {
            label.width() + 2
        } else {
            0
        };
        let width = u16::try_from(self.width).unwrap_or(u16::MAX);
        let lines = crate::tui::widgets::wrap::wrap_indented(
            &prefix,
            Line::styled(format!("{value}▏"), theme::active()),
            indent,
            width,
        );
        self.lines.extend(lines.into_iter().rev().take(4).rev());
    }
}

fn buttons(item: &Item) -> Vec<(char, &'static str)> {
    if item.queued {
        vec![('c', "Cancel answer")]
    } else if item.row.in_pane() {
        Vec::new()
    } else {
        let mut buttons = vec![
            ('d', "Dismiss"),
            (
                'r',
                if item.later {
                    "Cancel reminder"
                } else {
                    "Reminder"
                },
            ),
        ];
        if item.row.answerable() {
            buttons.push(('a', "Answer"));
        }
        buttons
    }
}
fn button_style(key: char, selected: bool) -> Style {
    match (selected, key) {
        (true, 'a') => theme::active(),
        (true, _) => theme::MUTED,
        (false, _) => theme::HINT,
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
