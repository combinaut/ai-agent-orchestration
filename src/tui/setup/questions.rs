use super::{App, Stage, TOOLS};
use crate::tui::widgets::picks::{self, Choice};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Question {
    Tools,
    Setting(usize),
    Model(usize, usize),
}

impl App {
    pub(super) fn questions(&self) -> Vec<Question> {
        let mut questions = vec![Question::Tools];
        for (i, _) in self.form.available() {
            questions.extend([Question::Model(i, 0), Question::Model(i, 1)]);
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

    pub(super) fn setting_error(&mut self, i: usize) -> Option<&'static str> {
        let field = &mut self.form.fields[i];
        if field.key == "herdr.bin" && field.text != self.initial {
            let home = &self.form.detected.home;
            let path = field
                .text
                .strip_prefix("~/")
                .or_else(|| field.text.strip_prefix("$HOME/"))
                .map_or_else(
                    || std::path::PathBuf::from(&field.text),
                    |tail| home.join(tail),
                );
            let Some(path) = crate::external::setup::executable(&path) else {
                return Some("Choose an executable Herdr file.");
            };
            field.text = path.display().to_string();
        }
        field.error()
    }

    pub(super) fn answer(&mut self) {
        let stage = match self.stage {
            Stage::Ask(i) if i + 1 < self.questions().len() => Stage::Ask(i + 1),
            Stage::Ask(_) => Stage::Plan,
            Stage::Plan => {
                self.install_attempt = super::InstallAttempt::Started;
                self.stage = Stage::Install;
                return;
            }
            Stage::Done => {
                self.outcome = super::startup::Outcome::Start;
                Stage::Exit
            }
            _ => return,
        };
        self.visit(stage);
    }

    pub(super) fn help(&self, q: Question) -> &str {
        if self.other.is_some() {
            return match q {
                Question::Model(i, role) if self.model_choices(i, role).len() == 1 => {
                    "Type provider/model-id, or press Enter empty to skip."
                }
                Question::Model(i, _) if TOOLS[i].local => {
                    "Type a model as provider/model-id, or press Enter empty to go back."
                }
                _ => "Type a model id, or press Enter empty to go back.",
            };
        }
        match q {
            Question::Tools => "Enter keeps the selected tools. Space changes the selection.",
            Question::Setting(i) => self.form.fields[i].help,
            Question::Model(0, 0) => "The model the Coordinator runs on. ↑↓ moves, Enter picks.",
            Question::Model(0, _) => "The model architects run on. ↑↓ moves, Enter picks.",
            Question::Model(_, 0) => "The model for routine tasks. ↑↓ moves, Enter picks.",
            Question::Model(_, _) => "The model for complex tasks. ↑↓ moves, Enter picks.",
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

    pub(super) fn model_choices(&self, tool: usize, role: usize) -> Vec<Choice> {
        picks::model_choices(&TOOLS[tool], role, &self.form.models[tool][role])
    }
}
