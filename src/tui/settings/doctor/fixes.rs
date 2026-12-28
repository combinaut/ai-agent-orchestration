use super::{App, Change, Check, Error, Mode, Panel, Result, batch};
use crate::domain::doctor::command;

#[derive(Default)]
pub(super) struct Plan {
    pub(super) armed: bool,
    pub(super) entries: Vec<(String, String)>,
    changes: Vec<Change>,
    commands: Vec<Vec<String>>,
}
impl Plan {
    pub(super) fn can_fix(check: &Check) -> bool {
        let f = &check.result;
        f.repair.is_some() || !f.command.is_empty() || !f.changes.is_empty()
    }
    pub(super) fn runnable(&self) -> bool {
        !self.changes.is_empty() || !self.commands.is_empty()
    }
    fn add(&mut self, check: &Check) {
        let finding = &check.result;
        let mut details = Vec::new();
        if let Some(step) = finding.repair {
            details.push(format!(
                "{} (back up conflicting files).",
                step.description()
            ));
            let command = vec!["setup".into(), step.id().into()];
            if !self.commands.contains(&command) {
                self.commands.push(command);
            }
        }
        if !finding.command.is_empty() {
            details.push(format!("$ {}", command(&finding.command)));
            self.commands.push(finding.command.clone());
        }
        for change in &finding.changes {
            details.push(format!(
                "Save {}: {} → {} and notify Coordinator.",
                change.key, change.current, change.model
            ));
            self.changes.push(change.clone());
        }
        if details.is_empty() {
            details.push(format!("Manual: {} {}", finding.message, check.hint));
        }
        self.entries.push((check.name.clone(), details.join("\n")));
    }
}
impl Panel {
    pub(super) fn preview(&mut self, i: usize) {
        if i > self.problems() || self.problems() == 0 {
            return;
        }
        let mut plan = Plan::default();
        for (n, c) in self.checks.iter().take(self.problems()).enumerate() {
            if i == 0 || i == n + 1 {
                plan.add(c);
            }
        }
        if plan
            .commands
            .iter()
            .any(|c| c.iter().any(|a| a == "--handoff"))
        {
            let status = self
                .checks
                .iter()
                .find(|c| c.name == "Herdr" && c.result.ok)
                .map_or("Agents may be live.", |c| &c.result.message);
            plan.entries.push((
                "Session handoff".into(),
                format!("Herdr will hand off the running session. {status}"),
            ));
        }
        self.plan = plan;
        self.enter(Mode::Preview);
    }
}

impl App {
    pub(super) fn run_fixes(&mut self) {
        self.doctor.log = None;
        let plan = std::mem::take(&mut self.doctor.plan);
        self.doctor.enter(Mode::Log);
        self.doctor.report.clear();
        self.doctor.checks.clear();
        self.doctor.advice.clear();
        for change in plan.changes {
            let msg = match self.save_model(&change) {
                Ok(()) => format!("Saved {} → {}", change.key, change.model),
                Err(e) => format!("{} failed: {e}", change.key),
            };
            self.doctor.report.push(msg);
        }
        if !plan.commands.is_empty() {
            let commands = plan.commands.iter().map(Vec::as_slice).collect::<Vec<_>>();
            match batch::start(&commands) {
                Ok(child) => {
                    self.doctor.process = Some(child);
                    self.doctor.log = Some(String::new());
                }
                Err(e) => self.doctor.report.push(format!("Cannot start fixes: {e}")),
            }
        }
        self.refresh();
    }

    fn save_model(&mut self, c: &Change) -> Result<()> {
        let setting = self
            .rows
            .iter()
            .find(|r| r.setting.key == c.key)
            .ok_or_else(|| Error("Unknown model setting".into()))?
            .setting;
        if self.draft.edits.contains_key(setting.env) {
            return Err(Error("Unsaved edit on the Models page.".into()));
        }
        let mut draft = super::super::Draft::default();
        draft.env.clone_from(&self.draft.env);
        self.store.reload(&mut draft)?;
        if draft.value(setting) != c.current {
            return Err(Error(
                "Model changed since diagnosis. Recheck with r.".into(),
            ));
        }
        draft.stage(setting, &c.model)?;
        let result = self.store.save(&mut draft);
        self.draft.pending.extend(draft.pending);
        result.map(drop)
    }
}
