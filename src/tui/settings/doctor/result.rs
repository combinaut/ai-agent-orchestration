use super::{Panel, batch};

pub(super) struct Step {
    pub(super) name: String,
    pub(super) text: String,
    pub(super) outcome: Option<Result<(), String>>,
    pub(super) command: Option<String>,
    pub(super) running: bool,
    pub(super) clone: Option<String>,
}

fn entry_noun(count: usize) -> &'static str {
    if count == 1 { "entry" } else { "entries" }
}

impl Step {
    pub(super) fn saved(name: String, outcome: Result<String, String>) -> Self {
        let text = outcome.as_ref().unwrap_or_else(|e| e).clone();
        Self {
            name,
            text,
            outcome: Some(outcome.map(drop)),
            command: None,
            running: false,
            clone: None,
        }
    }

    pub(super) fn command(name: &str, args: &[String], text: &str) -> Self {
        let clone = (args[0] == "prune").then(|| args[1].clone());
        Self {
            name: name.into(),
            text: text.into(),
            outcome: None,
            command: Some(args[0].clone()),
            running: false,
            clone,
        }
    }

    fn finish(&mut self) {
        let Some(command) = &self.command else { return };
        match command.as_str() {
            "retire" => self.text = self.text.replacen("Move ", "Moved ", 1),
            "setup" => self.text = "Setup repair finished.".into(),
            "prune-slots" => self.text = "Removed dead heavy-slot records.".into(),
            _ => {
                if let Some((version, _)) = self.text.split_once(" $ ") {
                    self.text = format!("Updated {version}");
                }
            }
        }
    }

    fn apply(&mut self, event: batch::Event) {
        if self.outcome.is_some() {
            return;
        }
        match event {
            batch::Event::Started => self.running = true,
            batch::Event::Pruned { count } => {
                let noun = entry_noun(count);
                self.text = format!("{count} old {noun} removed in");
            }
            batch::Event::Completed => {
                self.finish();
                self.outcome = Some(Ok(()));
            }
            batch::Event::Failed { reason } => self.outcome = Some(Err(reason)),
        }
    }
}

impl Panel {
    pub(super) fn update_steps(&mut self, records: Vec<batch::Record>) {
        let offset = self
            .report
            .iter()
            .take_while(|step| step.command.is_none())
            .count();
        for record in records {
            if let Some(step) = self.report.get_mut(offset.saturating_add(record.index)) {
                step.apply(record.event);
            }
        }
    }

    pub(super) fn read_status(&mut self) -> bool {
        let Some(status) = &mut self.status else {
            return false;
        };
        let Ok(records) = status.read() else {
            return false;
        };
        if records.is_empty() {
            return false;
        }
        self.update_steps(records);
        true
    }

    pub(super) fn fail_pending(&mut self, reason: &str) {
        for step in &mut self.report {
            if step.outcome.is_none() {
                step.outcome = Some(Err(reason.into()));
            }
        }
    }
}
