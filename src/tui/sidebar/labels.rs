use crate::domain::agents::{Options, text};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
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
        if self.worker && text(a, "agent") == "codex" && !name.is_empty() {
            return first(&[text(a, "title"), name]);
        }
        let parts = [terminal, tab, self.pane, name, self.workspace];
        if !self.worker {
            if let Some(s) = parts.iter().find(|s| {
                **s == "Coordinator" || s.starts_with("Architect::") || s.starts_with("PR::")
            }) {
                return s;
            }
            if matches!(text(&a["tokens"], "role"), "architect" | "coordinator") {
                return first(&parts);
            }
        }
        let terminal = if terminal.starts_with("Architect::") {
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

pub(crate) fn order_labels(data: &super::Snapshot) -> HashMap<String, String> {
    let agents: HashMap<_, _> = data
        .agents
        .iter()
        .map(|a| (text(a, "pane_id"), a))
        .collect();
    let tabs = super::labels(&data.tabs, "tab_id");
    let workspaces = workspace_names(data);
    let mut names = HashMap::new();
    let tagged: HashSet<_> = data
        .panes
        .iter()
        .filter(|p| text(&p["tokens"], "role") == "architect")
        .map(|p| text(p, "workspace_id"))
        .collect();
    for pane in &data.panes {
        let id = text(pane, "workspace_id");
        let role = text(&pane["tokens"], "role");
        if role != "architect" && (!role.is_empty() || tagged.contains(id)) {
            continue;
        }
        let agent = agents.get(text(pane, "pane_id")).copied();
        if let Some(workspace) = workspaces.get(id)
            && let Some(title) = order_name(workspace, pane, agent, &tabs, role)
        {
            names.insert(id.to_owned(), title);
        }
    }
    let mut result = workspaces;
    result.extend(names);
    result
}

fn order_name(
    workspace: &str,
    pane: &Value,
    agent: Option<&Value>,
    tabs: &HashMap<&str, &str>,
    role: &str,
) -> Option<String> {
    let mut merged = pane.as_object()?.clone();
    if let Some(fields) = agent.and_then(Value::as_object) {
        merged.extend(fields.clone());
    }
    let agent = Value::Object(merged);
    let label = Label {
        agent: &agent,
        tab: tabs
            .get(text(&agent, "tab_id"))
            .copied()
            .unwrap_or_default(),
        pane: text(pane, "label"),
        workspace,
        worker: false,
    };
    let title = label.session();
    if title.is_empty()
        || !(role == "architect" || title.starts_with("Architect::") || title.starts_with("PR::"))
    {
        return None;
    }
    Some(title.into())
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

fn workspace_names(data: &super::Snapshot) -> HashMap<String, String> {
    data.workspaces
        .iter()
        .map(|w| {
            let name = w
                .label
                .as_ref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&w.workspace_id);
            (w.workspace_id.clone(), name.clone())
        })
        .collect()
}
