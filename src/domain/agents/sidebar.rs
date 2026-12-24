use super::{Groups, SWATCHES};
use std::collections::{BTreeMap, HashMap};

pub(crate) struct Edits {
    initial: Groups,
    names: HashMap<String, String>,
    pub groups: Groups,
    colors: BTreeMap<String, String>,
}

impl Edits {
    pub(crate) fn new(groups: Groups, mut names: HashMap<String, String>) -> Self {
        names.retain(|id, _| groups.colors.contains_key(id));
        Self {
            names,
            initial: groups.clone(),
            groups,
            colors: BTreeMap::new(),
        }
    }

    pub(crate) fn architects(&self) -> impl Iterator<Item = (&str, &str)> {
        self.groups
            .order
            .iter()
            .filter_map(|id| self.names.get(id).map(|name| (id.as_str(), name.as_str())))
    }
    pub(crate) fn count(&self) -> usize {
        self.names.len()
    }

    pub(crate) fn move_architect(&mut self, from: usize, to: usize) {
        let slot = |i| {
            self.groups
                .order
                .iter()
                .enumerate()
                .filter(|(_, id)| self.names.contains_key(*id))
                .nth(i)
                .map(|(slot, _)| slot)
        };
        if let (Some(a), Some(b)) = (slot(from), slot(to)) {
            self.groups.order.swap(a, b);
        }
    }

    pub(crate) fn changes(&self) -> usize {
        let options = self
            .groups
            .options
            .iter()
            .filter(|(key, value)| self.initial.options.get(*key) != Some(*value));
        options.count() + self.colors.len() + usize::from(self.initial.order != self.groups.order)
    }

    pub(crate) fn option_changed(&self, key: &str) -> bool {
        self.initial.options.get(key) != self.groups.options.get(key)
    }

    pub(crate) fn order_changed(&self) -> bool {
        self.initial.order != self.groups.order || !self.colors.is_empty()
    }

    pub(crate) fn reset(&mut self) {
        self.groups.clone_from(&self.initial);
        self.colors.clear();
    }

    pub(crate) fn set_color(&mut self, id: &str, index: usize) {
        if self.groups.band(id) == index {
            return;
        }
        if self.initial.band(id) == index {
            self.colors.remove(id);
            self.groups.recolor(&self.initial, &self.colors, |key| {
                self.names.contains_key(key)
            });
            if self.groups.band(id) == index {
                return;
            }
        }
        self.colors.insert(id.into(), SWATCHES[index].0.into());
        self.groups.recolor(&self.initial, &self.colors, |key| {
            self.names.contains_key(key)
        });
    }

    pub(crate) fn merge(&self, live: &mut Groups) {
        for (key, value) in &self.groups.options {
            if self.initial.options.get(key) != Some(value) {
                live.options.insert(key.clone(), value.clone());
            }
        }
        if self.groups.order != self.initial.order {
            let ids = self
                .architects()
                .map(|(id, _)| id)
                .filter(|id| live.colors.contains_key(*id));
            let slots = live
                .order
                .iter_mut()
                .filter(|id| self.names.contains_key(*id));
            for (slot, id) in slots.zip(ids) {
                id.clone_into(slot);
            }
        }
        if !self.colors.is_empty() {
            let mut edits = self.colors.clone();
            edits.retain(|id, _| live.colors.contains_key(id));
            live.recolor(&live.clone(), &edits, |key| self.names.contains_key(key));
        }
    }
}
