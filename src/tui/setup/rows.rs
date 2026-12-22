use super::{App, Page, TOOLS};

pub(super) fn finish(herdr: bool, font: bool, hints: Vec<(&str, &str)>) -> Vec<String> {
    let mut steps = vec![];
    if font {
        steps.push("Restart your terminal, so the sidebar logos load.".to_owned());
    }
    if herdr {
        steps.push("Restart Herdr.".to_owned());
    }
    steps.extend(
        hints
            .into_iter()
            .map(|(label, hint)| format!("{label}: {hint}")),
    );
    let mut lines = vec![];
    if !steps.is_empty() {
        lines.push("To finish".into());
        lines.extend(
            steps
                .iter()
                .enumerate()
                .map(|(i, s)| format!("{}. {s}", i + 1)),
        );
        lines.push(String::new());
    }
    lines.push("Change settings later: orch popup settings".into());
    lines
}

fn tool_row(app: &App, i: usize) -> String {
    let tool = &TOOLS[i];
    let mark = if app.form.enabled[i] { "x" } else { " " };
    let status = if app.form.detected.found[i] {
        "found"
    } else {
        "not found"
    };
    let detail = match i {
        0 => "always on (architects run on it)".into(),
        _ if tool.local && !app.form.enabled[i] => "local models".into(),
        _ if !app.form.enabled[i] => String::new(),
        _ => {
            let [worker, smart] = &app.form.models[i];
            format!("worker {worker} · smart {smart}")
        }
    };
    format!("[{mark}] {:<14} {status:<11} {detail}", tool.name)
}

impl App {
    fn models(&self, i: usize) -> Vec<String> {
        let labels = if i == 0 {
            ["Coordinator", "Architect"]
        } else {
            ["Worker", "Smart"]
        };
        self.form.models[i]
            .iter()
            .enumerate()
            .map(|(n, v)| self.field(n, labels[n], v))
            .collect()
    }
    fn plan_rows(&self) -> Vec<String> {
        self.groups
            .iter()
            .flat_map(|g| {
                let arrow = if g.open { "▾" } else { "▸" };
                let changed = g.rows.len() - g.new;
                let unit = if changed == 1 { "change" } else { "changes" };
                let count = match (g.new, changed) {
                    (0, n) => format!("{n} {unit}"),
                    (n, 0) => format!("{n} new"),
                    (n, m) => format!("{n} new, {m} {unit}"),
                };
                let title = format!("{arrow} {}  ({count})", g.title);
                std::iter::once(title).chain(
                    g.rows
                        .iter()
                        .filter(|_| g.open)
                        .map(|(_, s)| format!("    {s}")),
                )
            })
            .collect()
    }
    pub(super) fn rows(&self) -> Vec<String> {
        match self.page {
            Page::Check => self.checks(),
            Page::Tools => (0..TOOLS.len()).map(|i| tool_row(self, i)).collect(),
            Page::Models(i) => self.models(i),
            Page::Settings => self
                .form
                .fields
                .iter()
                .enumerate()
                .map(|(n, f)| self.field(n, f.label, &f.text))
                .collect(),
            Page::Plan => self.plan_rows(),
            Page::Install => self
                .groups
                .iter()
                .map(|g| g.progress(self.current))
                .collect(),
            Page::Done => self.finish.clone(),
            Page::Exit => vec![],
        }
    }

    fn field(&self, n: usize, label: &str, value: &str) -> String {
        if n == self.index
            && let Some(editor) = &self.editor
        {
            return format!("{label}  [ {}▏ ]", editor.value());
        }
        let marker = if matches!(self.page, Page::Models(_))
            || self
                .form
                .fields
                .get(n)
                .is_some_and(|f| f.key.starts_with("models."))
        {
            " ▾"
        } else {
            ""
        };
        format!("{label}  [ {value}{marker} ]")
    }

    fn checks(&self) -> Vec<String> {
        let mut rows = self.form.detected.checks.clone();
        let font = rows.pop();
        for (i, tool) in TOOLS.iter().enumerate() {
            if self.form.detected.found[i] {
                rows.push(format!("✓ {}  found", tool.name));
            } else {
                rows.push(format!("○ {}  not found, skipped", tool.name));
            }
        }
        rows.extend(font);
        rows
    }

    pub(super) fn heading(&self) -> String {
        match self.page {
            Page::Check => "Check this machine".into(),
            Page::Tools => "Which AI tools should the kit use?".into(),
            Page::Models(i) => format!("{} models", TOOLS[i].name),
            Page::Settings => format!(
                "{} settings are missing. The defaults are filled in.",
                self.form.fields.len()
            ),
            Page::Plan if self.undo == Some(true) => "Restore old paths with current data?".into(),
            Page::Plan if self.groups.is_empty() => "Everything is up to date".into(),
            Page::Plan => "This is what will change".into(),
            Page::Install => "Installing".into(),
            Page::Done if self.undo == Some(true) => "✓ Setup undone".into(),
            Page::Done => "✓ Installed".into(),
            Page::Exit => String::new(),
        }
    }

    pub(super) fn hint(&self) -> &str {
        if !self.error.is_empty() {
            return &self.error;
        }
        match self.page {
            Page::Settings => self.form.fields[self.index].help,
            Page::Plan if !self.note.is_empty() => self.note,
            Page::Plan => "Old files are kept as backups.",
            Page::Models(i) if TOOLS[i].local => "Enter a local model as provider/model-id.",
            _ => "",
        }
    }

    pub(super) fn footer(&self) -> &'static str {
        if self.editor.is_some() {
            return "Enter save · Ctrl+U clear · Esc cancel";
        }
        match self.page {
            Page::Check => "Enter next · q quit",
            Page::Tools if self.index == 0 => {
                "↑↓ move · Enter models · Tab next · Esc back · q quit"
            }
            Page::Tools => "↑↓ move · Space on/off · Enter models · Tab next · Esc back · q quit",
            Page::Models(_) => "↑↓ move · Enter edit · Tab done · Esc back · q quit",
            Page::Settings => "↑↓ move · Enter edit · Tab next · Esc back · q quit",
            Page::Plan if self.undo == Some(true) => "Enter confirm undo · Esc cancel · q quit",
            Page::Plan if !self.error.is_empty() => "Enter review setup · q quit",
            Page::Plan => match self.selected() {
                Some((i, _)) if self.groups[i].open => {
                    "↑↓ move · ← close group · Enter install · Esc back · q quit"
                }
                Some(_) => "↑↓ move · → open group · Enter install · Esc back · q quit",
                None => "Enter finish · Esc back · q quit",
            },
            Page::Done => "Enter close",
            _ => "",
        }
    }
}
