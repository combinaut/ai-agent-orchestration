use super::Groups;
pub(crate) const SWATCHES: [(&str, &str); 8] = [
    ("Blue", "#4889d4"),
    ("Violet", "#a56bdb"),
    ("Ochre", "#b27b36"),
    ("Green", "#569737"),
    ("Pink", "#c831c8"),
    ("Indigo", "#747cdb"),
    ("Cyan", "#318fa8"),
    ("Teal", "#23867e"),
];
fn index(name: &str) -> Option<usize> {
    SWATCHES.iter().position(|(key, _)| *key == name)
}
impl Groups {
    pub(crate) fn band(&self, key: &str) -> usize {
        self.colors.get(key).and_then(|s| index(s)).unwrap_or(7)
    }
    pub(super) fn recolor(
        &mut self,
        initial: &Self,
        edits: &std::collections::BTreeMap<String, String>,
        visible: impl Fn(&str) -> bool,
    ) {
        let mut saved = Self {
            colors: initial.colors.clone(),
            chosen_colors: initial.chosen_colors.clone(),
            ..Self::default()
        };
        let chosen = saved.chosen_colors.get_or_insert_default();
        saved.colors.retain(|key, color| {
            !visible(key) || chosen.contains(key) || !edits.values().any(|v| v == color)
        });
        saved.colors.extend(edits.clone());
        chosen.extend(edits.keys().cloned());
        self.colors.clear();
        self.assign(&saved);
    }
    pub(super) fn assign(&mut self, saved: &Self) {
        let mut usage = [0usize; 8];
        usage[7] = usize::from(!self.pinned.is_empty());
        for key in &self.order {
            if let Some(i) = saved.colors.get(key).and_then(|c| index(c)) {
                self.colors.insert(key.clone(), SWATCHES[i].0.into());
                usage[i] += 1;
            }
        }
        self.chosen_colors = Some(
            self.colors
                .keys()
                .filter(|k| {
                    saved
                        .chosen_colors
                        .as_ref()
                        .is_none_or(|set| set.contains(*k))
                })
                .cloned()
                .collect(),
        );
        self.fill(usage);
    }
    fn fill(&mut self, mut usage: [usize; 8]) {
        let mut pending = Vec::new();
        for (i, key) in self.order.iter().enumerate() {
            if self.colors.contains_key(key) {
                continue;
            }
            let n = i % 8;
            if usage[n] > 0 {
                pending.push(key);
                continue;
            }
            usage[n] += 1;
            self.colors.insert(key.clone(), SWATCHES[n].0.into());
        }
        for key in pending {
            let n = (0..8).min_by_key(|n| usage[*n]).unwrap_or_default();
            usage[n] += 1;
            self.colors.insert(key.clone(), SWATCHES[n].0.into());
        }
    }
}
