use super::{Options, name_format::NameFormat, text};
use serde_json::Value;

pub(crate) struct Label<'a> {
    pub agent: &'a Value,
    pub tab: &'a str,
    pub pane: &'a str,
    pub workspace: &'a str,
    pub worker: bool,
}

pub(crate) fn is_worker(agent: &Value, owner: &str) -> bool {
    owner != text(agent, "workspace_id") || text(&agent["tokens"], "role") == "worker"
}

pub(crate) fn title(name: &str) -> String {
    let mut start = true;
    name.chars()
        .map(|c| {
            let upper = start;
            start = !c.is_alphabetic();
            if upper {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

fn first<'a>(values: &[&'a str]) -> &'a str {
    values
        .iter()
        .copied()
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

pub(crate) fn terminal_title(agent: &Value) -> &str {
    first(&[
        text(agent, "terminal_title_stripped"),
        text(agent, "terminal_title"),
    ])
}

pub(crate) fn is_identifier(agent: &Value, name: &str) -> bool {
    ["workspace_id", "pane_id", "terminal_id", "tab_id"]
        .iter()
        .any(|k| text(agent, k) == name)
}

impl Label<'_> {
    fn session(&self) -> &str {
        let a = self.agent;
        let terminal = terminal_title(a);
        let tab = if self.tab.chars().all(char::is_numeric) {
            ""
        } else {
            self.tab
        };
        let name = text(a, "name");
        if self.worker && matches!(text(a, "agent"), "codex" | "claude") && !name.is_empty() {
            return first(&[text(a, "title"), name]);
        }
        let format = NameFormat::default();
        let parts = [terminal, tab, self.pane, name, self.workspace];
        if !self.worker {
            if let Some(s) = parts.iter().find(|s| {
                **s == "Coordinator" || format.identify(s).is_some() || s.starts_with("PR::")
            }) {
                return s;
            }
            if matches!(text(&a["tokens"], "role"), "architect" | "coordinator") {
                return first(&parts);
            }
        }
        let terminal = if format.identify(terminal).is_some() {
            ""
        } else {
            terminal
        };
        first(&[text(a, "title"), terminal, tab, self.pane, name])
    }

    pub(crate) fn render(&self, o: &Options) -> String {
        let mut name = self.session();
        if is_identifier(self.agent, name) {
            name = self.workspace;
        }
        if o.on("trim") {
            name = name.strip_prefix("Worker::").unwrap_or(name);
            name = name
                .strip_prefix(&format!("{} - ", self.workspace))
                .unwrap_or(name);
        }
        let name = first(&[name, self.workspace]);
        match o.choice("label") {
            "Tab" if !self.tab.is_empty() => self.tab.to_owned(),
            "Both" if !self.tab.is_empty() && self.tab != name => format!("{} · {name}", self.tab),
            _ => name.to_owned(),
        }
    }
}
