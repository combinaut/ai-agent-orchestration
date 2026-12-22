pub(super) use super::done::{Login, done_rows, missing_logins};
use super::{App, Question, Stage, TOOLS};

impl App {
    pub(super) fn rows(&self) -> Vec<String> {
        let mut rows = match self.stage {
            Stage::Install => {
                return std::iter::once("Installing".into())
                    .chain(self.groups.iter().map(|g| g.progress(self.current)))
                    .collect();
            }
            Stage::Done if self.undo == Some(true) => {
                return std::iter::once("✔ Setup undone".into())
                    .chain(self.finish.clone())
                    .collect();
            }
            Stage::Done => return self.finish.clone(),
            Stage::Exit => return vec![],
            _ => self.form.detected.checks.clone(),
        };
        rows.push(String::new());
        let questions = self.questions();
        let answered = match self.stage {
            Stage::Ask(i) => i,
            _ => questions.len(),
        };
        for &q in &questions[..answered] {
            rows.push(format!("✔ {}: {}", self.label(q), self.value(q)));
        }
        if answered > 0 {
            rows.push(String::new());
        }
        self.prompt(&mut rows);
        rows
    }

    fn prompt(&self, rows: &mut Vec<String>) {
        match self.active() {
            Some(Question::Tools) => {
                rows.push("? Which AI tools should the kit use?".into());
                rows.push(format!("  {}", self.help(Question::Tools)));
                rows.extend((0..TOOLS.len()).map(|i| self.tool(i)));
            }
            Some(q @ Question::Model(i, role)) if self.other.is_none() => {
                rows.push(format!("? {}", self.label(q)));
                rows.push(format!("  {}", self.help(q)));
                rows.extend(self.model_choices(i, role).into_iter().map(|c| c.label));
            }
            Some(q @ Question::Model(..)) => {
                let text = self.other.as_deref().unwrap_or("");
                rows.push(format!("? {}  [ {text} ]", self.label(q)));
                rows.push(format!("  {}", self.help(q)));
            }
            Some(q) => {
                rows.push(format!("? {}  [ {} ]", self.label(q), self.value(q)));
                rows.push(format!("  {}", self.help(q)));
            }
            None if self.undo == Some(true) => {
                rows.push("Restore old paths with current data?".into());
            }
            None => self.plan_rows(rows),
        }
    }

    fn plan_rows(&self, rows: &mut Vec<String>) {
        if !self.note.is_empty() {
            rows.push(self.note.into());
        }
        rows.push(self.summary.clone());
        rows.extend(self.refusals.iter().cloned());
    }

    fn tool(&self, i: usize) -> String {
        let mark = if self.form.enabled[i] { "✔" } else { " " };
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

    pub(super) fn keys(&self) -> &'static str {
        match self.stage {
            Stage::Plan => self.plan_keys(),
            Stage::Ask(0) => "Tab  select      Space  toggle      Enter  next      Esc  quit",
            Stage::Ask(_)
                if self
                    .active()
                    .is_some_and(|q| matches!(q, Question::Model(..)))
                    && self.other.is_none() =>
            {
                "↑↓  move      Enter  pick      Esc  quit"
            }
            Stage::Ask(_)
                if self
                    .active()
                    .is_some_and(|q| matches!(q, Question::Model(..))) =>
            {
                "Type to edit      Ctrl+U  clear      Enter  accept      Esc  quit"
            }
            Stage::Ask(_) => "Type to edit      Ctrl+U  clear      Enter  next      Esc  quit",
            Stage::Done if self.undo != Some(true) => "Enter start · Esc quit",
            Stage::Done => "Enter  close",
            _ => "",
        }
    }

    fn plan_keys(&self) -> &'static str {
        if self.undo == Some(true) {
            return "Enter  confirm undo      Esc  cancel";
        }
        if !self.error.is_empty() {
            return if self.undo.is_some() {
                "Enter  Review setup      u  undo setup      Esc  quit"
            } else {
                "Enter  Review setup      Esc  quit"
            };
        }
        match (self.groups.is_empty(), self.undo.is_some()) {
            (true, true) => "Enter  done      u  undo setup      Esc  quit",
            (true, false) => "Enter  done      Esc  quit",
            (false, true) => "Enter  install      u  undo setup      Esc  quit",
            (false, false) => "Enter  install      Esc  quit",
        }
    }
}
