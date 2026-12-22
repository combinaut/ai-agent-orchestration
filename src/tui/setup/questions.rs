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
        for (i, enabled) in self.form.enabled.iter().enumerate() {
            if *enabled {
                questions.extend([Question::Model(i, 0), Question::Model(i, 1)]);
            }
        }
        questions.extend((0..self.form.fields.len()).map(Question::Setting));
        questions
    }

    pub(super) fn active(&self) -> Option<Question> {
        match self.stage {
            Stage::Ask(i) => Some(self.questions()[i]),
            _ => None,
        }
    }

    pub(super) fn answer(&mut self) {
        let stage = match self.stage {
            Stage::Ask(i) if i + 1 < self.questions().len() => Stage::Ask(i + 1),
            Stage::Ask(_) => Stage::Plan,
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
            Question::Tools => "Enter keeps the selected tools. Space changes the selection.",
            Question::Setting(i) => self.form.fields[i].help,
            Question::Model(0, 0) => {
                "The model the Coordinator runs on. Enter keeps it, or type another."
            }
            Question::Model(0, _) => {
                "The model architects run on. Enter keeps it, or type another."
            }
            Question::Model(i, _) if TOOLS[i].local => {
                "Enter keeps it, or type a model as provider/model-id."
            }
            Question::Model(_, 0) => {
                "The model for routine tasks. Enter keeps it, or type another."
            }
            Question::Model(_, _) => {
                "The model for complex tasks. Enter keeps it, or type another."
            }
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
