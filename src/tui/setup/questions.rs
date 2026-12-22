use super::{App, Stage, TOOLS};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Question {
    Tools,
    Setting(usize),
    Model(usize, usize),
}

impl App {
    pub(super) fn questions(&self) -> Vec<Question> {
        let mut questions = vec![Question::Tools];
        for (i, field) in self.form.fields.iter().enumerate() {
            if !TOOLS[0].models.contains(&field.key) {
                questions.push(Question::Setting(i));
            }
        }
        for (i, enabled) in self.form.enabled.iter().enumerate() {
            if *enabled {
                questions.extend([Question::Model(i, 0), Question::Model(i, 1)]);
            }
        }
        questions
    }

    pub(super) fn active(&self) -> Option<Question> {
        match self.stage {
            Stage::Ask(i) | Stage::Edit(i) => Some(self.questions()[i]),
            _ => None,
        }
    }

    pub(super) fn answer(&mut self) {
        let stage = match self.stage {
            Stage::Ask(i) if i + 1 < self.questions().len() => Stage::Ask(i + 1),
            Stage::Ask(_) | Stage::Edit(_) => Stage::Plan,
            Stage::Pick => Stage::Edit(self.index),
            Stage::Plan => {
                self.stage = Stage::Install;
                return;
            }
            Stage::Done => {
                self.start = self.undo != Some(true);
                Stage::Exit
            }
            _ => return,
        };
        self.visit(stage);
    }

    pub(super) fn help(&self, q: Question) -> &str {
        match q {
            Question::Tools => "Detected tools are selected by default. Enter keeps this list.",
            Question::Setting(i) => self.form.fields[i].help,
            Question::Model(0, 0) => "Claude model for the Coordinator. Enter keeps it.",
            Question::Model(0, _) => "Claude model for architects. Enter keeps it.",
            Question::Model(i, _) if TOOLS[i].local => "Enter a local model as provider/model-id.",
            Question::Model(_, 0) => "Model for routine worker tasks. Enter keeps it.",
            Question::Model(_, _) => "Model for complex worker tasks. Enter keeps it.",
        }
    }

    pub(super) fn label(&self, question: Question) -> String {
        match question {
            Question::Tools => "AI tools".into(),
            Question::Setting(i) => self.form.fields[i].label.into(),
            Question::Model(0, role) => ["Coordinator model", "Architect model"][role].into(),
            Question::Model(i, role) => {
                let role = ["worker", "smart"][role];
                format!("{} {role} model", TOOLS[i].name)
            }
        }
    }

    pub(super) fn value(&self, question: Question) -> String {
        let value = match question {
            Question::Tools => {
                return TOOLS
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.form.enabled[*i])
                    .map(|(_, t)| t.name)
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            Question::Setting(i) => &self.form.fields[i].text,
            Question::Model(i, role) => &self.form.models[i][role],
        };
        let home = &self.form.detected.home;
        let path = std::path::Path::new(value);
        if path.is_absolute()
            && !home.as_os_str().is_empty()
            && let Ok(tail) = path.strip_prefix(home)
        {
            return format!("~/{}", tail.display());
        }
        value.clone()
    }
}
