use super::{Groups, Snapshot, Space, text};
use std::collections::{HashMap, HashSet};
#[derive(Default)]
struct Index<'a> {
    leads: HashSet<&'a str>,
    pinned: HashSet<&'a str>,
    roots: HashMap<&'a str, &'a str>,
    ids: HashSet<&'a str>,
    saved_pins: HashSet<&'a str>,
    previous: HashSet<&'a str>,
}
impl<'a> Index<'a> {
    fn new(data: &'a Snapshot, saved: &'a Groups) -> Self {
        let mut result = Self::default();
        result
            .saved_pins
            .extend(saved.pinned.iter().map(String::as_str));
        result
            .previous
            .extend(saved.order.iter().map(String::as_str));
        for w in &data.workspaces {
            result.ids.insert(&w.workspace_id);
            if let Some(t) = &w.worktree
                && !t.is_linked_worktree
            {
                result.roots.insert(&t.repo_key, &w.workspace_id);
            }
        }
        for p in &data.panes {
            let key = text(p, "workspace_id");
            match text(&p["tokens"], "role") {
                "coordinator" => {
                    result.pinned.insert(key);
                }
                "architect" => {
                    result.leads.insert(key);
                }
                _ => (),
            }
        }
        result
    }
    fn classify(&mut self, w: &'a Space, saved: &Groups, out: &mut Groups) {
        let id = w.workspace_id.as_str();
        let owner = text(&w.tokens, "owner");
        let restore = owner.is_empty() && !self.leads.contains(id);
        if self.pinned.contains(id) || restore && self.saved_pins.contains(id) {
            out.pinned.push(id.into());
            self.leads.remove(id);
            return;
        }
        if self.leads.contains(id) {
            return;
        }
        let owner = if restore {
            saved.owners.get(id).map_or("", String::as_str)
        } else {
            owner
        };
        if id != owner && self.ids.contains(owner) {
            out.owners.insert(id.into(), owner.into());
        } else if self.previous.contains(id) {
            self.leads.insert(id);
        } else if let Some(t) = &w.worktree
            && t.is_linked_worktree
            && let Some(root) = self.roots.get(t.repo_key.as_str())
        {
            out.owners.insert(id.into(), (*root).into());
        }
    }
}
impl Groups {
    pub(crate) fn resolve(data: &Snapshot, mut saved: Self) -> Self {
        let mut index = Index::new(data, &saved);
        let mut out = Self::default();
        for w in &data.workspaces {
            index.classify(w, &saved, &mut out);
        }
        out.order = saved
            .order
            .iter()
            .chain(data.workspaces.iter().map(|w| &w.workspace_id))
            .filter(|k| index.leads.remove(k.as_str()))
            .cloned()
            .collect();
        out.options = std::mem::take(&mut saved.options);
        out.assign(&saved);
        out.tags = saved.tags;
        out
    }
    pub(crate) fn owner<'a>(&'a self, id: &'a str) -> &'a str {
        self.owners.get(id).map_or(id, String::as_str)
    }
    pub(crate) fn shift(&mut self, id: &str, step: isize) -> bool {
        let Some(i) = self.order.iter().position(|key| key == self.owner(id)) else {
            return false;
        };
        let Some(j) = i.checked_add_signed(step).filter(|j| *j < self.order.len()) else {
            return false;
        };
        self.order.swap(i, j);
        true
    }
    pub(crate) fn spaces<'a>(&'a self, data: &'a Snapshot) -> Vec<&'a str> {
        let mut children: HashMap<&str, Vec<&str>> = self
            .pinned
            .iter()
            .chain(&self.order)
            .map(|k| (k.as_str(), vec![k.as_str()]))
            .collect();
        let mut others = vec![];
        for w in &data.workspaces {
            let id = w.workspace_id.as_str();
            if children.contains_key(id) {
                continue;
            }
            children
                .get_mut(self.owner(id))
                .unwrap_or(&mut others)
                .push(id);
        }
        self.pinned
            .iter()
            .chain(&self.order)
            .filter_map(|k| children.remove(k.as_str()))
            .flatten()
            .chain(others)
            .collect()
    }
}
#[test]
fn worker_moves_with_lead() {
    let data:Snapshot=serde_json::from_value(serde_json::json!({"workspaces":[{"workspace_id":"w","tokens":{"owner":"a"}},{"workspace_id":"a"},{"workspace_id":"b"},{"workspace_id":"top"}],"panes":[{"workspace_id":"top","tokens":{"role":"coordinator"}},{"workspace_id":"b","tokens":{"role":"architect"}},{"workspace_id":"a","tokens":{"role":"architect"}}]})).unwrap();
    let mut g = Groups::resolve(&data, Groups::default());
    assert_eq!(g.spaces(&data), ["top", "a", "w", "b"]);
    assert!(!g.shift("w", -1));
    assert!(g.shift("w", 1));
    let restored = Groups::resolve(&data, g);
    assert_eq!(restored.spaces(&data), ["top", "b", "a", "w"]);
    assert_eq!(restored.colors["a"], "Blue");
}
