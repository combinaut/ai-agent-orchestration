mod input;
use super::{Config, jump, load, terminal::Terminal};
use crate::domain::todo::{
    Error,
    editor::{Action, Editor},
    follow::{Page, Row},
};
use std::{fs, path::PathBuf};

pub(crate) struct Files {
    pub status: PathBuf,
    pub output: PathBuf,
    pub state: PathBuf,
    pub queue: PathBuf,
    pub questions: PathBuf,
}

#[derive(Default)]
struct Session {
    page: Page,
    typed: String,
    footer: String,
    editor: Option<Editor>,
    escape: String,
    herdr: String,
}

impl Files {
    fn active(&self, text: &str) -> Vec<Row> {
        let saved = load(&self.state).unwrap_or_default();
        let mut rows = saved.rows(text);
        let now = crate::external::popup::now();
        let hidden = self.output.with_file_name("user-todo-state.json");
        let view = fs::read(hidden)
            .ok()
            .and_then(|data| serde_json::from_slice::<crate::todo::Hidden>(&data).ok())
            .unwrap_or_default();
        rows.retain(|r| {
            !saved.review.held(&r.id)
                && !matches!(
                    view.visibility(r.wait(), now),
                    crate::todo::Visibility::Later(_)
                )
        });
        rows
    }

    pub(crate) fn follow(&self, config: &Config, pane: Option<String>) -> Result<(), Error> {
        let mut term = Terminal::enter()?;
        let mut session = Session {
            footer: "keyboard: number then Enter to jump".into(),
            herdr: config.herdr(),
            ..Session::default()
        };
        let pane = pane
            .filter(|s| !s.is_empty())
            .or_else(|| std::env::var("HERDR_PANE_ID").ok())
            .filter(|s| !s.is_empty());
        let mut count = None;
        loop {
            let text = fs::read_to_string(&self.output).unwrap_or_default();
            let rows = self.active(&text);
            if let Some(id) = pane.as_ref().filter(|_| count != Some(rows.len())) {
                jump::report(&session.herdr, id, rows.len());
                count = Some(rows.len());
            }
            let size = term.size();
            let answer = session
                .editor
                .as_ref()
                .map_or_else(Vec::new, |e| e.footer(size));
            let queued = self.queued(&session.herdr);
            let frame = session
                .page
                .screen(&rows, &queued, size, &session.footer, &answer);
            let Some(input) = term.next(&frame)? else {
                return Ok(());
            };
            session.keys(self, &rows, &input);
        }
    }
}

impl Session {
    fn key(&mut self, files: &Files, rows: &[Row], c: char) {
        if let Some(editor) = &mut self.editor {
            let action = editor.input(c, rows);
            self.edit(files, action);
            return;
        }
        match c {
            'n' => self.page.index += 1,
            'p' => self.page.index = self.page.index.saturating_sub(1),
            '0'..='9' if self.typed.len() < 20 => {
                self.typed.push(c);
                self.footer = format!("selected {}", self.typed);
            }
            '\x7f' | '\x08' => {
                self.typed.pop();
            }
            'a' | '\n' | '\r' => self.select(files, rows, c),
            _ => {}
        }
    }

    fn select(&mut self, files: &Files, rows: &[Row], c: char) {
        let choice = if self.typed.is_empty() {
            Some(self.page.selected)
        } else {
            self.typed
                .parse::<usize>()
                .ok()
                .and_then(|i| i.checked_sub(1))
        };
        let Some(i) = choice.filter(|&i| i < rows.len()) else {
            if c != 'a' {
                self.footer = format!("not found: item {}", self.typed);
                self.typed.clear();
            }
            return;
        };
        self.typed.clear();
        self.page.selected = i;
        if c == 'a' && !rows[i].answerable() {
            self.footer = "Press Enter to answer in the pane".into();
        } else if c == 'a' {
            self.editor = Some(Editor::new(&rows[i]));
        } else {
            self.jump(files, &rows[i], i);
        }
    }

    fn jump(&mut self, files: &Files, row: &Row, index: usize) {
        self.page.selected = index;
        self.footer = match jump::jump(&self.herdr, &row.text, row.wait().owner) {
            Ok(message) if row.in_pane() => message,
            Ok(message) => files
                .remove(row, None)
                .map_or_else(|e| e.to_string(), |()| format!("{message} (removed)")),
            Err(message) => message,
        };
    }

    fn edit(&mut self, files: &Files, action: Action) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        match action {
            Action::Cancel => self.footer = "answer cancelled".into(),
            Action::Edit => return,
            Action::Send(answer) => match files.remove(&editor.row, Some(&answer)) {
                Ok(()) => self.footer = "answer queued".into(),
                Err(error) => {
                    editor.error = error.to_string();
                    return;
                }
            },
        }
        self.editor = None;
    }
}
