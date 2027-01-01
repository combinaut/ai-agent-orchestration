use super::{Kind, Setting, choices, label};
use crate::{
    domain::settings::EFFORTS,
    providers::wizard::TOOLS,
    tui::widgets::{picks, step},
};
use crossterm::event::KeyCode;

pub(in crate::tui::settings) struct Picker {
    pub(in crate::tui::settings) choices: Vec<picks::Choice>,
    pub(in crate::tui::settings) index: usize,
}

pub(in crate::tui::settings) fn default_value(setting: &Setting) -> &str {
    model(setting)
        .map(|(tool, role)| tool.defaults[role])
        .filter(|default| !default.is_empty())
        .unwrap_or(setting.default)
}

fn model(setting: &Setting) -> Option<(&'static crate::providers::wizard::Tool, usize)> {
    TOOLS.iter().find_map(|tool| {
        tool.models
            .iter()
            .position(|&key| key == setting.key)
            .map(|role| (tool, role))
    })
}

impl Picker {
    pub(super) fn open(setting: &Setting, current: &str) -> Option<Self> {
        if let Some((tool, role)) = model(setting) {
            let current = if current.starts_with('<') && current.ends_with('>') {
                ""
            } else {
                current
            };
            let choices = picks::model_choices(tool, role, current);
            let selected = if current.is_empty() {
                tool.defaults[role]
            } else {
                current
            };
            return Some(Self::new(choices, selected));
        }
        match setting.kind {
            Kind::Effort | Kind::Reasoning => {
                Some(Self::new(effort_choices(setting, current), current))
            }
            Kind::Stay => Some(Self::new(marked(setting, current), current)),
            _ => None,
        }
    }

    pub(in crate::tui::settings) fn new(choices: Vec<picks::Choice>, selected: &str) -> Self {
        let index = choices
            .iter()
            .position(|choice| choice.value.as_deref() == Some(selected))
            .unwrap_or_default();
        Self { choices, index }
    }

    pub(super) fn selected(&self) -> Option<String> {
        self.choices[self.index].value.clone()
    }

    pub(in crate::tui::settings) fn step(&mut self, key: KeyCode) {
        self.index = step(self.index, key, self.choices.len());
    }
}

fn marked(setting: &Setting, current: &str) -> Vec<picks::Choice> {
    let mark = |&value: &&'static str| {
        picks::Choice::marked(value, value, value == current, value == setting.default)
    };
    choices(setting.kind).iter().map(mark).collect()
}

fn effort_choices(setting: &Setting, current: &str) -> Vec<picks::Choice> {
    let mut choices: Vec<_> = (setting.kind == Kind::Effort)
        .then_some("")
        .into_iter()
        .chain(EFFORTS.iter().copied())
        .map(|value| {
            picks::Choice::marked(
                value,
                label(setting.kind, value),
                value == current,
                value == setting.default,
            )
        })
        .collect();
    if setting.kind == Kind::Reasoning {
        if !EFFORTS.contains(&current) {
            choices.push(picks::Choice::marked(current, current, true, false));
        }
        choices.push(picks::Choice::other());
    }
    choices
}
