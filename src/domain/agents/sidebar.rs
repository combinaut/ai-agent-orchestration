use super::{Groups, SWATCHES};
use std::collections::{BTreeMap, HashMap};

pub(crate) struct Edits {
    initial: Groups,
    pub groups: Groups,
    colors: BTreeMap<String, String>,
}

impl Edits {
    pub(crate) fn new(groups: Groups) -> Self {
        Self {
            initial: groups.clone(),
            groups,
            colors: BTreeMap::new(),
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
            self.groups.recolor(&self.initial, &self.colors);
            if self.groups.band(id) == index {
                return;
            }
        }
        self.colors.insert(id.into(), SWATCHES[index].0.into());
        self.groups.recolor(&self.initial, &self.colors);
    }

    pub(crate) fn merge(&self, live: &mut Groups) {
        for (key, value) in &self.groups.options {
            if self.initial.options.get(key) != Some(value) {
                live.options.insert(key.clone(), value.clone());
            }
        }
        if self.groups.order != self.initial.order {
            let positions: HashMap<_, _> = self
                .groups
                .order
                .iter()
                .enumerate()
                .map(|(i, k)| (k, i))
                .collect();
            live.order
                .sort_by_key(|id| positions.get(id).copied().unwrap_or(usize::MAX));
        }
        if !self.colors.is_empty() {
            let mut edits = self.colors.clone();
            edits.retain(|id, _| live.colors.contains_key(id));
            live.recolor(&live.clone(), &edits);
        }
    }
}
