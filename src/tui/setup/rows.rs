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
            Stage::Verify => return self.progress.clone(),
            Stage::Done => return self.finish.clone(),
            Stage::Exit => return vec![],
            _ => self.form.detected.checks.clone(),
        };
        rows.push(String::new());
        let mut questions = self.questions();
        if self.stage == Stage::Plan {
            questions.extend((1..self.form.fields.len()).map(Question::Setting));
        }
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
            None => self.plan_rows(rows),
        }
    }

    fn plan_rows(&self, rows: &mut Vec<String>) {
        rows.extend(
            self.notes
                .iter()
                .filter(|note| !note.is_empty())
                .map(ToString::to_string),
        );
        rows.extend(self.backup.clone());
        if self.groups.iter().any(|g| g.registers_services) {
            rows.push("Setup installs watcher services by default.".into());
        }
        for hook in self.groups.iter().flat_map(|g| &g.hooks) {
            rows.push(format!("Install {hook}"));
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
            Stage::Ask(_) => "Type to edit      Enter  next      Esc  quit",
            Stage::Verify => "Esc quit · Ctrl+C quit",
            Stage::Done => "Enter start · Esc quit",
            Stage::Install => "Esc  stop",
            Stage::Exit => "",
        }
    }

    fn plan_keys(&self) -> &'static str {
        if !self.error.is_empty() {
            "Enter  Review setup      Esc  quit"
        } else if self.groups.is_empty() {
            "Enter  done      Esc  quit"
        } else {
            "Enter  install      Esc  quit"
        }
    }
}
