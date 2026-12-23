use super::{App, Focus, Tab, help::help};

impl App {
    pub(super) fn details(&self) -> String {
        if matches!(self.focus, Focus::Close) {
            if self.changes() == 0 {
                return "Retry before closing?".into();
            }
            return "Apply changes before closing?".into();
        }
        if self.appearance_open() {
            return String::new();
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
            _ if self.sidebar.picking() => "↑↓ preview  ↵ pick  esc cancel".into(),
            _ if self.sidebar_open() => self.sidebar.hint(),
            _ if self.status_open() => self.status_keys().into(),
            _ if self.update_open() => "/ filter".into(),
            _ if self.doctor_open() => self.doctor.hint(),
            _ => self.keys(),
        }
    }

    fn status_keys(&self) -> &'static str {
        if self
            .current()
            .is_some_and(|r| self.draft.writable(r.setting).is_err())
        {
            return "status line: r revert  ⇥ next section";
        }
        "status line: space on/off  ⇧↑↓ move  ⇥ next section"
    }

    fn keys(&self) -> String {
        let main = "↵ edit  u default  / filter";
        if self
            .current()
            .is_some_and(|r| self.draft.edits.contains_key(r.setting.env))
        {
            return format!("r revert · {main}");
        }
        main.into()
    }
}
