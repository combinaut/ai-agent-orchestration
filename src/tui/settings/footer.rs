use super::{App, Focus, Page, Side, help::help};

impl App {
    pub(super) fn details(&self) -> String {
        if self.sidebar_open() || self.status_open() || self.side == Side::List {
            return String::new();
        }
        let Some(row) = self.current() else {
            return String::new();
        };
        let s = row.setting;
        let (description, effect) = help(s.key);
        let mut lines = Vec::new();
        if matches!(row.page, Page::Models | Page::Panels)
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
            Focus::Filter => "Enter matches".into(),
            Focus::Close if self.changes() == 0 => "a retry · s skip".into(),
            Focus::Close => "a Apply · s skip".into(),
            _ if self.sidebar.picking() => "Enter pick".into(),
            _ if self.side == Side::List => "Enter open  / filter".into(),
            _ if self.sidebar_open() => self.sidebar.hint(self.page).into(),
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
            return "r revert  / filter";
        }
        "Space on/off  Shift+↑↓ move  r revert  / filter"
    }

    fn keys(&self) -> String {
        let main = "Enter edit  u default  / filter";
        if self
            .current()
            .is_some_and(|r| self.draft.edits.contains_key(r.setting.env))
        {
            return format!("r revert · {main}");
        }
        main.into()
    }
}
