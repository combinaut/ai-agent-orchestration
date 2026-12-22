use super::Error;
use crate::domain::settings::{self, Setting, edit::Draft};

pub(crate) use crate::domain::agents::providers::wizard::{TOOLS, Tool};

#[derive(Default)]
pub(crate) struct Detection {
    pub home: std::path::PathBuf,
    pub found: [bool; TOOLS.len()],
    pub checks: Vec<String>,
    pub author: String,
    pub codex_model: String,
    pub bin: String,
    pub socket: String,
}

pub(crate) struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub text: String,
}

pub(crate) struct Form {
    pub detected: Detection,
    pub enabled: [bool; TOOLS.len()],
    pub models: [[String; 2]; TOOLS.len()],
    pub fields: Vec<Field>,
    draft: Draft,
    original: String,
}

fn setting(key: &str) -> Result<&'static Setting, Error> {
    settings::settings()
        .find(|s| s.key == key)
        .ok_or_else(|| Error::Probe(format!("unknown setting {key}")))
}

fn empty(value: &str) -> bool {
    value.is_empty() || value.starts_with('<') && value.ends_with('>')
}

impl Form {
    pub(crate) fn new(text: &str, detected: Detection, first: bool) -> Result<Self, Error> {
        let mut draft = Draft::default();
        draft.load(text)?;
        let configured = draft.enabled();
        let explicit = !draft.value(setting("providers.enabled")?).is_empty();
        let enabled = std::array::from_fn(|i| {
            i == 0
                || if first && !explicit {
                    detected.found[i] || configured_tool(&draft, &TOOLS[i], &configured)
                } else {
                    configured.split(',').any(|id| id == TOOLS[i].id)
                }
        });
        let models = answers::models(&draft, &detected)?;
        let fields = missing(&draft, &detected)?;
        Ok(Self {
            detected,
            enabled,
            models,
            fields,
            draft,
            original: text.into(),
        })
    }

    fn providers(&self, draft: &mut Draft) -> Result<(), Error> {
        let key = setting("providers.enabled")?;
        let implicit = self.draft.value(key).is_empty();
        let selected = TOOLS
            .iter()
            .enumerate()
            .filter(|(i, tool)| {
                self.enabled[*i]
                    && !(implicit
                        && tool.id == "codex"
                        && self.models[*i].iter().all(|s| empty(answer(s))))
            })
            .map(|(_, t)| t.id)
            .collect::<Vec<_>>();
        let inferred = draft.enabled();
        let paired = TOOLS
            .iter()
            .zip(&self.models)
            .any(|(tool, models)| tool.id == "codex" && models.iter().all(|v| !empty(answer(v))));
        if !implicit || paired || !selected.iter().copied().eq(inferred.split(',')) {
            draft.stage(key, &selected.join(","))?;
        }
        Ok(())
    }
    pub(crate) fn render(&self) -> Result<String, Error> {
        let mut draft = self.draft.clone();
        for (i, tool) in TOOLS.iter().enumerate().filter(|(i, _)| self.enabled[*i]) {
            stage_models(&mut draft, tool, &self.models[i])?;
        }
        self.providers(&mut draft)?;
        for field in &self.fields {
            draft.stage(setting(field.key)?, answer(&field.text))?;
        }
        Ok(draft.render(&self.original, &draft.changed(false))?)
    }
}

fn fill_defaults(values: &mut [String; 2], tool: &Tool) {
    if tool.id == "codex" && values.iter().any(|s| !empty(s)) {
        for value in values.iter_mut().filter(|s| empty(s)) {
            value.clear();
        }
        return;
    }
    for (value, default) in values.iter_mut().zip(tool.defaults) {
        if empty(value) {
            *value = default.into();
        }
    }
}

fn stage_models(draft: &mut Draft, tool: &Tool, values: &[String; 2]) -> Result<(), Error> {
    for (key, value) in tool.models.into_iter().zip(values) {
        draft.stage(setting(key)?, answer(value))?;
    }
    Ok(())
}

type Suggestion<'a> = (&'static str, &'static str, &'static str, &'a str);
fn defaults(detected: &Detection) -> [Suggestion<'_>; 5] {
    [
        (
            "pr.author",
            "PR author",
            "GitHub login for pull request watchers. Enter keeps it.",
            detected.author.as_str(),
        ),
        (
            "models.coordinator",
            "Coordinator model",
            "Claude model used by the Coordinator.",
            TOOLS[0].defaults[0],
        ),
        (
            "models.architect",
            "Architect model",
            "Claude model used by architects.",
            TOOLS[0].defaults[1],
        ),
        (
            "herdr.bin",
            "Herdr executable",
            "Where Herdr is installed. Enter keeps it.",
            &detected.bin,
        ),
        (
            "herdr.socket",
            "Herdr socket",
            "Where Herdr listens for connections. Enter keeps it.",
            &detected.socket,
        ),
    ]
}
fn missing(draft: &Draft, detected: &Detection) -> Result<Vec<Field>, Error> {
    let mut fields = vec![];
    for (key, label, help, default) in defaults(detected) {
        let s = setting(key)?;
        if empty(draft.value(s)) || draft.note(s) == "default" {
            fields.push(Field {
                key,
                label,
                help,
                text: default.into(),
            });
        }
    }
    Ok(fields)
}

mod answers;
use answers::{answer, configured_tool};
