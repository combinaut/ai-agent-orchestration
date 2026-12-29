use crate::domain::agents::{Options, name_format::NameFormat, text};
use serde_json::Value;
use std::collections::HashMap;
pub(super) struct Label<'a> {
    pub agent: &'a Value,
    pub tab: &'a str,
    pub pane: &'a str,
    pub workspace: &'a str,
    pub worker: bool,
}
fn first<'a>(values: &[&'a str]) -> &'a str {
    values
        .iter()
        .copied()
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}
impl Label<'_> {
    fn session(&self) -> &str {
        let a = self.agent;
        let terminal = first(&[
            text(a, "terminal_title_stripped"),
            text(a, "terminal_title"),
        ]);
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
    pub(super) fn render(&self, o: &Options) -> String {
        let mut name = self.session();
        if ["workspace_id", "pane_id", "terminal_id", "tab_id"]
            .iter()
            .any(|k| text(self.agent, k) == name)
        {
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

pub(crate) fn order_labels(
    data: &super::Snapshot,
    groups: &super::Groups,
) -> HashMap<String, String> {
    let mut index = super::Index::new(data, groups);
    let defaults = super::Groups::default();
    let options = Options::new(groups, "Text");
    let options = if options.choice("label") == "Tab" {
        Options::new(&defaults, "Text")
    } else {
        options
    };
    let mut names = HashMap::new();
    for (i, agent) in data.agents.iter().enumerate() {
        let row = index.info(i, agent, "", 0.);
        if !row.worker() {
            names
                .entry(row.owner.to_owned())
                .or_insert_with(|| row.label(&index.names, &options));
        }
    }
    names
}

pub(crate) fn sample(o: &Options) -> String {
    Label {
        agent: &serde_json::json!({"title":"Worker::Search"}),
        tab: "Index",
        pane: "",
        workspace: "Docs",
        worker: true,
    }
    .render(o)
}
