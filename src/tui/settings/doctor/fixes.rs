use super::{App, Change, Check, Error, Mode, Panel, Result, batch};
use crate::domain::doctor::command;

#[derive(Default)]
pub(super) struct Plan {
    pub(super) armed: bool,
    pub(super) wait: bool,
    pub(super) last_enter: Option<std::time::Instant>,
    pub(super) handoff: bool,
    pub(super) manual: Vec<(String, String)>,
    pub(super) entries: Vec<(String, String)>,
    changes: Vec<(String, Change)>,
    pub(super) steps: Vec<super::result::Step>,
    pub(super) commands: Vec<Vec<String>>,
}
impl Plan {
    pub(super) fn can_fix(check: &Check) -> bool {
        let f = &check.result;
        f.repair.is_some()
            || !f.cleanup.is_empty()
            || !f.command.is_empty()
            || !f.changes.is_empty()
    }
    pub(super) fn runnable(&self) -> bool {
        !self.changes.is_empty() || !self.commands.is_empty()
    }
    fn setup(&mut self, step: crate::domain::setup::Repair) -> String {
        let command = vec!["setup".into(), step.id().into()];
        if self.commands.contains(&command) {
            return "Included in the same setup repair.".into();
        }
        self.commands.push(command);
        format!("{} (back up conflicting files).", step.description())
    }
    fn add(&mut self, check: &Check) {
        let finding = &check.result;
        let mut details = Vec::new();
        let name = super::name(&check.name);
        let first = self.commands.len();
        for text in &finding.needs_you {
            self.manual.push((name.clone(), text.clone()));
        }
        for action in &finding.cleanup {
            details.push(action.description());
            self.commands.push(action.arguments());
        }
        if let Some(step) = finding.repair {
            details.push(self.setup(step));
        }
        if !finding.command.is_empty() {
            let update = command(&finding.command);
            details.push(format!("{} $ {update}", finding.message));
            self.commands.push(finding.command.clone());
        }
        for change in &finding.changes {
            details.push(format!(
                "Save {}: {} → {} and notify Coordinator.",
                change.key, change.current, change.model
            ));
            self.changes.push((name.clone(), change.clone()));
        }
        if details.is_empty() {
            if finding.needs_you.is_empty() {
                self.manual.push((name, finding.message.clone()));
            }
            return;
        }
        self.add_steps(&name, first, &details);
        self.entries.push((name, details.join("\n")));
    }

    fn add_steps(&mut self, name: &str, first: usize, details: &[String]) {
        for (args, text) in self.commands[first..].iter().zip(details) {
            self.steps
                .push(super::result::Step::command(name, args, text));
        }
    }
}
impl Panel {
    pub(super) fn preview(&mut self, i: usize) {
        if i > self.problems() || self.problems() == 0 {
            return;
        }
        let mut plan = Plan::default();
        let mut selected = self.checks[..self.problems()]
            .iter()
            .enumerate()
            .filter(|(n, _)| i == 0 || i == n + 1)
            .map(|(_, check)| check)
            .collect::<Vec<_>>();
        selected.sort_by_key(|check| batch::handoff(&check.result.command));
        for check in selected {
            plan.handoff |= batch::handoff(&check.result.command);
            plan.add(check);
        }
        self.plan = plan;
        self.enter(Mode::Preview);
    }
}

impl App {
    pub(super) fn run_fixes(&mut self) {
        self.doctor.log = None;
        let plan = std::mem::take(&mut self.doctor.plan);
        self.doctor.enter(Mode::Result);
        self.doctor.report.clear();
        self.doctor.index = 0;
        self.doctor.selection = super::input::Selection::First;
        self.doctor.checks.clear();
        self.doctor.advice.clear();
        for (name, change) in plan.changes {
            let outcome = match self.save_model(&change) {
                Ok(()) => Ok(format!("Saved {} → {}", change.key, change.model)),
                Err(e) => Err(format!("{}: {e}", change.key)),
            };
            self.doctor
                .report
                .push(super::result::Step::saved(name, outcome));
        }
        self.doctor.report.extend(plan.steps);
        if !plan.commands.is_empty() {
            let commands = plan.commands.iter().map(Vec::as_slice).collect::<Vec<_>>();
            match batch::start(&commands) {
                Ok((child, status)) => {
                    self.doctor.status = Some(status);
                    self.doctor.process = Some(child);
                    self.doctor.log = Some(String::new());
                }
                Err(e) => self
                    .doctor
                    .fail_pending(&format!("Cannot start fixes: {e}")),
            }
        }
        self.doctor.recheck_if_idle();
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
        result.map(drop).map_err(|error| {
            if error.0 == crate::external::settings::COORDINATOR_REQUIRED {
                return Error(
                    "Changes not saved. Start the Coordinator, then run this fix again.".into(),
                );
            }
            error
        })
    }
}
