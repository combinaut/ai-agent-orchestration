pub(crate) mod icons;
pub(crate) mod labels;
mod layout;
mod rows;
use crate::domain::agents::{Activity, Groups, Options, Snapshot, text};
pub(crate) use layout::{render, strip};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct Renderer {
    activity: HashMap<String, Activity>,
    cursor: usize,
    pub animated: bool,
}
pub(crate) struct Update {
    pub method: &'static str,
    pub params: Value,
}
struct Row<'a> {
    id: &'a str,
    current: &'a Value,
    desired: Value,
    pane: bool,
}
impl Row<'_> {
    fn patch(&self) -> Option<Update> {
        let mut changes = json!({});
        for k in self.current.as_object().into_iter().flat_map(|m| m.keys()) {
            if k.starts_with("side_") && !self.current[k].is_null() {
                changes[k] = Value::Null;
            }
        }
        for (k, v) in self.desired.as_object()? {
            if self.current[k] == *v {
                changes.as_object_mut()?.remove(k);
            } else {
                changes[k] = v.clone();
            }
        }
        if changes.as_object()?.is_empty() {
            return None;
        }
        let (method, key) = if self.pane {
            ("pane.report_metadata", "pane_id")
        } else {
            ("workspace.report_metadata", "workspace_id")
        };
        Some(Update {
            method,
            params: json!({(key):self.id,"source":"plugin:combinaut.agents","tokens":changes}),
        })
    }
}
fn labels<'a>(items: &'a [Value], id: &str) -> HashMap<&'a str, &'a str> {
    items
        .iter()
        .map(|v| (text(v, id), text(v, "label")))
        .collect()
}
impl Renderer {
    pub(crate) fn paint(
        &mut self,
        data: &Snapshot,
        g: &Groups,
        o: &Options,
        now: f64,
    ) -> Vec<Update> {
        let mut rows = self.rows(data, g, o, now);
        let mut icons = HashMap::new();
        for (row, a) in rows.iter().zip(&data.agents) {
            icons
                .entry(text(a, "workspace_id"))
                .or_insert_with(|| rows::icons(&row.desired));
        }
        rows.extend(data.workspaces.iter().map(|w| {
            Row {
                id: &w.workspace_id,
                current: &w.tokens,
                desired: icons
                    .remove(w.workspace_id.as_str())
                    .unwrap_or_else(|| json!({})),
                pane: false,
            }
        }));
        let mut updates = Vec::new();
        for _ in 0..rows.len() {
            let row = &rows[self.cursor % rows.len()];
            self.cursor = (self.cursor + 1) % rows.len();
            if let Some(update) = row.patch() {
                updates.push(update);
            }
            if updates.len() == 64 {
                break;
            }
        }
        updates
    }
    fn rows<'a>(&mut self, data: &'a Snapshot, g: &Groups, o: &Options, now: f64) -> Vec<Row<'a>> {
        let mut index = Index::new(data, g);
        let mut previous = std::mem::take(&mut self.activity);
        self.animated = false;
        let mut result = Vec::new();
        for (i, a) in data.agents.iter().enumerate() {
            let terminal = text(a, "terminal_id");
            let mut activity = previous
                .remove(terminal)
                .unwrap_or_else(|| Activity::new(now));
            let status = activity.update(a, now, o);
            self.activity.insert(terminal.to_owned(), activity);
            self.animated |= status == "working" && o.on("animate");
            let info = index.info(i, a, status, now);
            result.push(Row {
                id: text(a, "pane_id"),
                current: &a["tokens"],
                desired: info.tokens(g, o, &index.names),
                pane: true,
            });
        }
        result
    }
}
struct Index<'a> {
    tabs: HashMap<&'a str, &'a str>,
    panes: HashMap<&'a str, &'a str>,
    names: HashMap<&'a str, &'a str>,
    owners: Vec<&'a str>,
    seen: HashSet<&'a str>,
}
impl<'a> Index<'a> {
    fn new(data: &'a Snapshot, g: &'a Groups) -> Self {
        Self {
            tabs: labels(&data.tabs, "tab_id"),
            panes: labels(&data.panes, "pane_id"),
            names: data
                .workspaces
                .iter()
                .map(|w| {
                    (
                        w.workspace_id.as_str(),
                        w.label
                            .as_deref()
                            .filter(|v| !v.is_empty())
                            .unwrap_or(&w.workspace_id),
                    )
                })
                .collect(),
            owners: data
                .agents
                .iter()
                .map(|a| g.owner(text(a, "workspace_id")))
                .collect(),
            seen: HashSet::new(),
        }
    }
    fn info(&mut self, i: usize, a: &'a Value, status: &'static str, now: f64) -> rows::Info<'a> {
        let owner = self.owners[i];
        let next = self.owners.get(i + 1);
        rows::Info {
            a,
            owner,
            status,
            now,
            first: self.seen.insert(owner),
            gap: next.is_some_and(|v| *v != owner),
            tab: self
                .tabs
                .get(text(a, "tab_id"))
                .copied()
                .unwrap_or_default(),
            pane: self
                .panes
                .get(text(a, "pane_id"))
                .copied()
                .unwrap_or_default(),
        }
    }
}
#[cfg(test)]
mod tests;

#[test]
fn group_spacing_remains_after_last_worker_closes() {
    let mut data: Snapshot =
        serde_json::from_str(include_str!("../../../tests/fixtures/sidebar.json")).unwrap();
    data.agents[2]["workspace_id"] = json!("separate");
    data.agents[2]["tokens"]["role"] = json!("architect");
    let mut groups = Groups::resolve(&data, Groups::default());
    groups.options.insert("gap".into(), json!(true));
    let options = Options::new(&groups, "Text");
    let mut renderer = Renderer::default();
    let before = renderer.paint(&data, &groups, &options, 0.);
    assert!(before[0].params["tokens"]["side_gap"].is_null());
    assert_eq!(before[1].params["tokens"]["side_gap"], "⠀");
    data.agents.remove(1);
    let after = renderer.paint(&data, &groups, &options, 0.);
    assert_eq!(after[0].params["tokens"]["side_gap"], "⠀");
}
