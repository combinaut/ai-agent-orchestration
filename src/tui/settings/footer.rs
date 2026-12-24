use super::{App, Focus, Page, Side, help::help};
use unicode_width::UnicodeWidthStr;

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

    #[cfg(test)]
    pub(super) fn footer(&self) -> String {
        self.footer_for(usize::MAX)
    }

    pub(super) fn footer_for(&self, max_width: usize) -> String {
        let text = match &self.focus {
            Focus::Edit(_, editor) => editor.footer().into(),
            Focus::Filter => "Enter matches  Esc back".into(),
            Focus::Close if self.changes() == 0 => "a retry · s skip  Esc back".into(),
            Focus::Close => "a Apply · s skip  Esc back".into(),
            _ if self.sidebar.picking() => "Enter pick  Esc back".into(),
            _ if self.side == Side::List => "Enter open  / filter".into(),
            _ if self.sidebar_open() => self.sidebar.hint(self.page).into(),
            _ if self.status_open() => self.status_keys().into(),
            _ if self.update_open() => "/ filter".into(),
            _ if self.doctor_open() => self.doctor.hint(),
            _ => self.keys(),
        };
        fit_esc_back(&text, max_width)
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

fn fit_esc_back(text: &str, max_width: usize) -> String {
    let Some(prefix) = text.strip_suffix("  Esc back") else {
        return text.to_owned();
    };
    let mut parts: Vec<&str> = prefix.split(" · ").collect();
    while parts.len() > 1 {
        let candidate = format!("{}  Esc back", parts.join(" · "));
        if candidate.width() <= max_width {
            return candidate;
        }
        parts.remove(parts.len() - 2);
    }
    text.to_owned()
}

#[cfg(test)]
#[test]
fn fit_esc_back_drops_middle_hints_to_fit_44_columns() {
    let full = "Enter edit · a add · x delete · J/K move · s confirm  Esc back";
    let fitted = fit_esc_back(full, 42);
    assert!(fitted.ends_with("s confirm  Esc back"), "{fitted}");
    assert!(fitted.width() <= 42, "{fitted}");
    assert_eq!(fit_esc_back(full, 100), full);
}
