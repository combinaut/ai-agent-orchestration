use super::Page;
use crate::domain::agents::Groups;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub(in crate::tui::settings) struct OptionRow {
    pub page: Page,
    pub key: &'static str,
    pub name: &'static str,
    values: Vec<Value>,
}

fn row(page: Page, key: &'static str, name: &'static str, values: Vec<Value>) -> OptionRow {
    OptionRow {
        page,
        key,
        name,
        values,
    }
}

pub(in crate::tui::settings) static DISPLAY: LazyLock<Vec<OptionRow>> = LazyLock::new(|| {
    let toggle = || vec![true.into(), false.into()];
    vec![
        row(
            Page::Rows,
            "label",
            "Row label",
            vec!["Name".into(), "Tab".into(), "Both".into()],
        ),
        row(
            Page::Rows,
            "icons",
            "Vendor icons",
            vec!["Font".into(), "Text".into(), "Off".into()],
        ),
        row(Page::Order, "bands", "Group colours", toggle()),
        row(
            Page::Rows,
            "headers",
            "Group headings",
            vec![false.into(), true.into()],
        ),
        row(Page::Rows, "gap", "Group spacing", toggle()),
        row(Page::Rows, "trim", "Short names", toggle()),
        row(Page::Marks, "marks", "State marks", toggle()),
        row(Page::Marks, "animate", "Animate work", toggle()),
        row(
            Page::Marks,
            "hold_done",
            "Done tick",
            vec![json!("until seen"), json!(6), json!(30), json!(0)],
        ),
        row(
            Page::Marks,
            "hold_question",
            "Keep question while status is unknown",
            toggle(),
        ),
        row(
            Page::Marks,
            "grace",
            "Idle grace (seconds)",
            vec![json!(2.5), json!(0), json!(1), json!(5)],
        ),
        row(
            Page::Marks,
            "fresh",
            "Fresh for (minutes)",
            [15, 30, 60, 0, 5].map(Value::from).into(),
        ),
        row(
            Page::Marks,
            "stale",
            "Fade after (minutes)",
            [480, 720, 1440, 90, 120, 240].map(Value::from).into(),
        ),
        row(
            Page::Theme,
            "palette",
            "Panel background",
            vec!["Plum".into(), "Herdr".into(), "Slate".into()],
        ),
        row(
            Page::Theme,
            "theme",
            "Appearance",
            vec!["System".into(), "Light".into(), "Dark".into()],
        ),
        row(
            Page::Theme,
            "path",
            "Tab bar path",
            vec!["Compact".into(), "Full".into(), "Off".into()],
        ),
        row(Page::Theme, "branch", "Tab bar branch", toggle()),
        row(
            Page::Theme,
            "extras",
            "Tab bar to-do and pane tokens",
            toggle(),
        ),
    ]
});

pub(in crate::tui::settings) fn options(page: Page) -> impl Iterator<Item = &'static OptionRow> {
    DISPLAY.iter().filter(move |row| row.page == page)
}

impl OptionRow {
    pub(in crate::tui::settings) fn normalize(&self, groups: &mut Groups, icons: &'static str) {
        let saved = groups.options.get(self.key);
        let default = if self.key == "icons" {
            Value::from(icons)
        } else {
            self.values[0].clone()
        };
        let value = self
            .values
            .iter()
            .find(|v| saved.is_some_and(|s| s == *v || s.is_number() && s.as_f64() == v.as_f64()));
        groups
            .options
            .insert(self.key.into(), value.cloned().unwrap_or(default));
    }

    pub(in crate::tui::settings) fn cycle(&self, groups: &mut Groups) {
        let value = &groups.options[self.key];
        if let Some(next) = super::super::editor::next_choice(&self.values, value) {
            groups
                .options
                .insert(self.key.into(), self.values[next].clone());
        }
    }
}
