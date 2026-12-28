use super::{Panel, batch};

pub(super) struct Step {
    pub(super) name: String,
    pub(super) text: String,
    pub(super) outcome: Option<Result<(), String>>,
    pub(super) label: String,
    pub(super) clone: Option<String>,
}

fn entry_noun(count: &str) -> &'static str {
    if count == "1" { "entry" } else { "entries" }
}

impl Step {
    pub(super) fn saved(name: String, outcome: Result<String, String>) -> Self {
        let text = outcome.as_ref().unwrap_or_else(|e| e).clone();
        Self {
            name,
            text,
            outcome: Some(outcome.map(drop)),
            label: String::new(),
            clone: None,
        }
    }

    pub(super) fn command(name: &str, args: &[String], text: &str) -> Self {
        let clone = (args[0] == "prune").then(|| args[1].clone());
        Self {
            name: name.into(),
            text: text.into(),
            outcome: None,
            label: batch::label(args),
            clone,
        }
    }

    fn finish(&mut self) {
        if let Some(name) = self.label.strip_prefix("retire ") {
            self.text = format!("Moved {name} to bindings/retired");
        } else if self.label.starts_with("setup ") {
            self.text = "Setup repair finished.".into();
        } else if self.label == "prune-slots" {
            self.text = "Removed dead heavy-slot records.".into();
        } else if let Some((version, _)) = self.text.split_once(" $ ") {
            self.text = format!("Updated {version}");
        }
    }

    fn apply(&mut self, lines: &mut std::str::Lines<'_>) -> bool {
        let running = format!("Running {}", self.label);
        if !lines.any(|line| line == running) {
            return false;
        }
        let completed = format!("Completed {}", self.label);
        let failed = format!("{} failed: ", self.label);
        for line in lines {
            if line == completed {
                self.finish();
                self.outcome = Some(Ok(()));
                return true;
            }
            if let Some(reason) = line.strip_prefix(&failed) {
                self.outcome = Some(Err(reason.into()));
                return true;
            }
            if self.clone.is_some()
                && let Some(count) = line
                    .strip_prefix("Pruned ")
                    .and_then(|s| s.split_once(" records in "))
                    .map(|(count, _)| count)
            {
                let noun = entry_noun(count);
                self.text = format!("{count} old {noun} removed in");
            }
        }
        false
    }
}

impl Panel {
    pub(super) fn update_steps(&mut self) {
        let mut lines = self.log.as_deref().unwrap_or_default().lines();
        for step in &mut self.report {
            if step.outcome.is_some() {
                continue;
            }
            if !step.apply(&mut lines) {
                break;
            }
        }
    }

    pub(super) fn fail_pending(&mut self, reason: &str) {
        for step in &mut self.report {
            if step.outcome.is_none() {
                step.outcome = Some(Err(reason.into()));
            }
        }
    }
}
