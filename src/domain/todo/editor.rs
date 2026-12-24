use super::{
    answers::MAX_ANSWER_CHARS,
    choices,
    follow::{Row, printable, wrap},
};

pub(crate) struct Editor {
    pub row: Row,
    pub error: String,
    pub(crate) entry: String,
    pub(crate) options: Vec<String>,
    gone: bool,
}

pub(crate) enum Action {
    Send(String),
    Cancel,
    Edit,
}

impl Editor {
    pub(crate) fn new(row: &Row) -> Self {
        Self {
            row: row.clone(),
            options: choices(&row.text).into_iter().map(str::to_owned).collect(),
            entry: String::new(),
            error: String::new(),
            gone: false,
        }
    }
    pub(crate) fn input(&mut self, c: char, rows: &[Row]) -> Action {
        if c == '\x1b' {
            return Action::Cancel;
        }
        self.gone |= !rows
            .iter()
            .any(|r| r.id == self.row.id && r.generation == self.row.generation);
        if self.gone {
            return Action::Edit;
        }
        self.key(c)
    }

    pub(crate) fn paste(&mut self, text: &str) {
        self.error.clear();
        if !self.options.is_empty() || self.gone {
            return;
        }
        let existing = self.entry.chars().count();
        let incoming = text.chars().take(MAX_ANSWER_CHARS + 1).count();
        if existing + incoming > MAX_ANSWER_CHARS {
            self.error = format!("Answer limit: {MAX_ANSWER_CHARS} characters");
            return;
        }
        self.entry
            .extend(text.chars().map(|c| if c.is_control() { ' ' } else { c }));
    }

    pub(crate) fn key(&mut self, c: char) -> Action {
        self.error.clear();
        if !self.options.is_empty() {
            return self.choose(c);
        }
        match c {
            '\n' | '\r' if !self.entry.trim().is_empty() => {
                return Action::Send(self.entry.trim().into());
            }
            '\n' | '\r' => self.error = "Answer required".into(),
            '\x7f' | '\x08' => {
                self.entry.pop();
            }
            c if c.is_control() => {}
            _ if self.entry.chars().count() >= MAX_ANSWER_CHARS => {
                self.error = format!("Answer limit: {MAX_ANSWER_CHARS} characters");
            }
            _ => self.entry.push(c),
        }
        Action::Edit
    }
    fn choose(&mut self, c: char) -> Action {
        if c == 't' {
            self.options.clear();
        }
        c.to_digit(10)
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| self.options.get(i as usize))
            .map_or(Action::Edit, |s| Action::Send(s.clone()))
    }
    fn prompt(&self) -> String {
        if self.options.is_empty() {
            return format!("Answer: {}▏ (Enter sends; Esc cancels)", self.entry);
        }
        let options = self
            .options
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}: {}", i + 1, printable(s)))
            .collect::<Vec<_>>()
            .join(" · ");
        format!("{options} · t type · Esc cancels")
    }
    pub(crate) fn footer(&self, (width, height): (usize, usize)) -> Vec<String> {
        let width = width.saturating_sub(1).max(1);
        if self.gone {
            return vec![wrap("that item is gone; Esc cancels the answer", width)[0].into()];
        }
        let mut lines = Vec::new();
        if !self.error.is_empty() {
            lines.push(wrap(&self.error, width)[0].into());
        }
        let limit = height
            .saturating_sub(3)
            .clamp(1, 4)
            .saturating_sub(lines.len())
            .max(1);
        let prompt = self.prompt();
        let parts = wrap(&prompt, width);
        lines.extend(
            parts[parts.len().saturating_sub(limit)..]
                .iter()
                .map(|s| (*s).to_string()),
        );
        lines
    }
}
