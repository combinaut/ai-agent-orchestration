use super::{App, Focus, Tab, help::help};

impl App {
    pub(super) fn details(&self) -> String {
        if matches!(self.focus, Focus::Close) {
            if self.changes() == 0 {
                return "Retry before closing?".into();
            }
            return "Apply changes before closing?".into();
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
            Focus::Edit(_, editor) => editor.footer().into(),
            Focus::Filter => "Enter matches · Esc back".into(),
            Focus::Close if self.changes() == 0 => "a retry · s skip · Esc back".into(),
            Focus::Close => "a Apply · s skip · Esc back".into(),
            _ if self.sidebar_open() => self.sidebar.hint().into(),
            _ if self.update_open() => "←→ tab · a Apply · / filter · Esc/q close".into(),
            _ if self.doctor_open() => self.doctor.hint(),
            _ => self.keys(),
        }
    }

    fn status_keys(&self) -> &'static str {
        if self
            .current()
            .is_some_and(|r| self.draft.writable(r.setting).is_err())
        {
            return "↑↓ select · a Apply · r revert";
        }
        "←→ tab · ↑↓ select · Space toggle · Shift+↑↓ move · a Apply · r reset · q close"
    }

    fn keys(&self) -> String {
        if self.status_open() {
            return self.status_keys().into();
        }
        let main = match self.tab {
            Tab::Models | Tab::Panels | Tab::Advanced => {
                "Enter edit · u default · a Apply · / filter"
            }
            _ => "←→ tab · ↑↓ select · Enter edit · u default · a Apply · / filter · Esc/q close",
        };
        if self
            .current()
            .is_some_and(|r| self.draft.edits.contains_key(r.setting.env))
        {
            return format!("r revert · {main}");
        }
        main.into()
    }
}
