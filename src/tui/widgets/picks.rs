use crate::providers::wizard::Tool;

pub(in crate::tui) struct Choice {
    pub(in crate::tui) label: String,
    pub(in crate::tui) swatch: Option<ratatui::style::Color>,
    pub(in crate::tui) value: Option<String>,
}

impl Choice {
    pub(in crate::tui) fn marked(value: &str, label: &str, current: bool, default: bool) -> Self {
        let tag = match (current, default) {
            (true, true) => "current · default",
            (true, false) => "current",
            (false, true) => "default",
            (false, false) => "",
        };
        let label = if tag.is_empty() {
            label.into()
        } else {
            format!("{label:<26} {tag}")
        };
        Self {
            label,
            swatch: None,
            value: Some(value.into()),
        }
    }

    pub(in crate::tui) fn other() -> Self {
        Self {
            label: "Other…".into(),
            swatch: None,
            value: None,
        }
    }
}

pub(in crate::tui) fn model_choices(tool: &Tool, role: usize, current: &str) -> Vec<Choice> {
    let default = tool.defaults[role];
    let mut choices = Vec::new();
    if !current.is_empty() {
        choices.push(Choice::marked(current, current, true, current == default));
    }
    for &id in tool.known {
        if id != current {
            choices.push(Choice::marked(id, id, false, id == default));
        }
    }
    if !default.is_empty() && default != current && !tool.known.contains(&default) {
        choices.push(Choice::marked(default, default, false, true));
    }
    choices.push(Choice::other());
    choices
}
