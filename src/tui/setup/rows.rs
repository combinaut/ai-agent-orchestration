use super::{App, Question, Stage, TOOLS};

pub(super) fn finish(herdr: bool, font: bool, hints: Vec<(&str, &str)>) -> Vec<String> {
    let mut steps = vec![];
    if font {
        steps.push("Restart your terminal, so the sidebar logos load.".to_owned());
    }
    if herdr {
        steps.push("Restart Herdr.".to_owned());
    }
    steps.extend(
        hints
            .into_iter()
            .map(|(label, hint)| format!("{label}: {hint}")),
    );
    let mut lines = vec![];
    if !steps.is_empty() {
        lines.push("To finish".into());
        lines.extend(
            steps
                .iter()
                .enumerate()
                .map(|(i, s)| format!("{}. {s}", i + 1)),
        );
        lines.push(String::new());
    }
    lines.push("Change settings later: orch popup settings".into());
    lines
}

impl App {
    pub(super) fn rows(&self) -> Vec<String> {
        let mut rows = match self.stage {
            Stage::Install => {
                return std::iter::once("Installing".into())
                    .chain(self.groups.iter().map(|g| g.progress(self.current)))
                    .collect();
            }
            Stage::Done => {
                let title = if self.undo == Some(true) {
                    "✓ Setup undone"
                } else {
                    "✓ Installed"
                };
                return std::iter::once(title.into())
                    .chain(self.finish.clone())
                    .collect();
            }
            Stage::Exit => return vec![],
            _ => self.form.detected.checks.clone(),
        };
        rows.push(String::new());
        let questions = self.questions();
        let answered = match self.stage {
            Stage::Ask(i) => i,
            Stage::Edit(_) | Stage::Pick => 0,
            _ => questions.len(),
        };
        for &q in &questions[..answered] {
            rows.push(format!("✔ {}: {}", self.label(q), self.value(q)));
        }
        self.prompt(&mut rows, &questions);
        rows
    }

    fn prompt(&self, rows: &mut Vec<String>, questions: &[Question]) {
        if self.stage == Stage::Pick {
            rows.push("Which answer do you want to change?".into());
            rows.extend(
                questions
                    .iter()
                    .map(|&q| format!("{}: {}", self.label(q), self.value(q))),
            );
            return;
        }
        match self.active() {
            Some(Question::Tools) => {
                rows.push("Which AI tools should the kit use?".into());
                rows.extend((0..TOOLS.len()).map(|i| self.tool(i)));
            }
            Some(q) => rows.push(format!("{}  [ {} ]", self.label(q), self.value(q))),
            None if self.undo == Some(true) => {
                rows.push("Restore old paths with current data?".into());
            }
            None => {
                rows.push(String::new());
                if !self.note.is_empty() {
                    rows.push(self.note.into());
                }
                if self.undo.is_some() {
                    rows.push("u  undo setup".into());
                }
                rows.push(self.summary.clone());
            }
        }
    }

    fn tool(&self, i: usize) -> String {
        let mark = if self.form.enabled[i] { "x" } else { " " };
        let status = if self.form.detected.found[i] {
            "found"
        } else {
            "not found"
        };
        let detail = match i {
            0 => " · required for architects",
            _ if TOOLS[i].local => " · local models",
            _ => "",
        };
        format!("[{mark}] {:<14} {status}{detail}", TOOLS[i].name)
    }

    pub(super) fn hint(&self) -> &str {
        if !self.error.is_empty() {
            return &self.error;
        }
        match self.active() {
            Some(Question::Setting(i)) => self.form.fields[i].help,
            Some(Question::Model(i, _)) if TOOLS[i].local => {
                "Enter a local model as provider/model-id."
            }
            _ => "",
        }
    }

    pub(super) fn keys(&self) -> &'static str {
        match self.stage {
            Stage::Plan if self.undo == Some(true) => "Enter  confirm undo      Esc  cancel",
            Stage::Plan if !self.error.is_empty() => "Enter  Review setup      Esc  quit",
            Stage::Plan => "Enter  install      e  change an answer      Esc  quit",
            Stage::Pick => "Tab  select      Enter  edit      Esc  quit",
            Stage::Ask(0) | Stage::Edit(0) => {
                "Tab  select      Space  toggle      Enter  answer      Esc  quit"
            }
            Stage::Ask(_) | Stage::Edit(_) => {
                "Type to edit      Ctrl+U  clear      Enter  answer      Esc  quit"
            }
            Stage::Done if self.undo != Some(true) => "Enter  start now      Esc  quit",
            Stage::Done => "Enter  close",
            _ => "",
        }
    }
}

pub(super) fn next_steps(form: &super::Form, signed_in: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines = vec!["Next steps".into()];
    for (tool, enabled) in TOOLS.iter().zip(form.enabled) {
        if !enabled {
            continue;
        }
        let login = match tool.id {
            "claude" => "claude auth login",
            "codex" => "codex login",
            "gemini" => "agy login",
            _ => continue,
        };
        if signed_in(tool.id) {
            lines.push(format!("✔ {} signed in", tool.name));
        } else {
            lines.push(login.into());
        }
    }
    lines.extend([
        "herdr".into(),
        "claude".into(),
        "/coordinate".into(),
        String::new(),
    ]);
    lines
}
