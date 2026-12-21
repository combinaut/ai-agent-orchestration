use super::{App, Focus, Tab, editor::choices, help::help};

impl App {
    pub(super) fn details(&self) -> String {
        if matches!(self.focus, Focus::Close) {
            if self.doctor_open() {
                return "Other settings have unsaved changes or a pending notification.".into();
            }
            if self.draft.edits.is_empty() {
                return "Apply pending. a Retry · s Skip · Esc back".into();
            }
            return "Unsaved changes. a Apply · s Skip · Esc back".into();
        }
        let Some(row) = self.current() else {
            return String::new();
        };
        let s = row.setting;
        let (description, effect) = help(s.key);
        let mut lines = Vec::new();
        if matches!(row.tab, Tab::Models | Tab::Panels)
            || !s.key.ends_with(&format!(".{}", row.name))
        {
            lines.push(s.key.into());
        }
        lines.push(description.to_owned());
        if self.draft.env.contains_key(s.env) {
            lines.push(format!(
                "{} · Overridden in this editor.",
                self.draft.note(s)
            ));
        } else {
            lines.push(effect.to_owned());
        }
        lines.join("\n")
    }

    pub(super) fn footer(&self) -> String {
        match &self.focus {
            Focus::Close if self.doctor_open() => "w Save and close   s Skip   Esc Back".into(),
            Focus::Edit(_, editor) => editor.footer().into(),
            Focus::Filter => "Enter Matches   Esc Back".into(),
            Focus::Close if self.draft.edits.is_empty() => "a Retry   s Skip   Esc Back".into(),
            Focus::Close => "a Apply   s Skip   Esc Back".into(),
            _ if self.sidebar_open() => self.sidebar.hint().into(),
            _ if self.update_open() => {
                "←→ Tab   ↑↓ Scroll   a Apply   / Filter   Esc/q Close".into()
            }
            _ if self.doctor_open() => self.doctor.hint(),
            _ => self.keys(),
        }
    }

    fn status_keys(&self) -> &'static str {
        if self
            .current()
            .is_some_and(|r| self.draft.writable(r.setting).is_err())
        {
            return "↑↓ Select   r Revert";
        }
        "↑↓ Select   Space Toggle   ⇧↑↓ Move   s Save   r Reset"
    }

    fn keys(&self) -> String {
        let mut keys = vec![];
        if self.query.is_none() {
            keys.push("←→ Tab");
        }
        if self.status_open() {
            keys.push(self.status_keys());
        } else if let Some(row) = self.current() {
            keys.push("↑↓ Select   Enter Edit");
            if !choices(row.setting.kind).is_empty() {
                keys.push("Space Toggle");
            }
            keys.push("u Default");
            if self.draft.edits.contains_key(row.setting.env) {
                keys.push("r Revert");
            }
        }
        if self.tab == Tab::Advanced && self.query.is_none() {
            keys.push("o Open in editor");
        }
        if self.query.is_some() {
            keys.push("Esc Back");
        }
        keys.push("a Apply   / Filter   q Close");
        keys.join("   ")
    }
}
