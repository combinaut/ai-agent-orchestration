use super::Groups;
pub(crate) const COORDINATOR_BAND: usize = 7;

pub(crate) const SWATCHES: [(&str, &str); 16] = [
    ("Blue", "#4889d4"),
    ("Violet", "#a56bdb"),
    ("Ochre", "#b27b36"),
    ("Green", "#569737"),
    ("Pink", "#c831c8"),
    ("Indigo", "#747cdb"),
    ("Cyan", "#318fa8"),
    ("Teal", "#23867e"),
    ("Orange", "#df641a"),
    ("Yellow", "#c09b00"),
    ("Lime", "#7ca814"),
    ("Mint", "#26a87c"),
    ("Sky", "#38a4e3"),
    ("Rose", "#da4888"),
    ("Grey", "#7a8090"),
    ("Red", "#d63535"),
];
fn index(name: &str) -> Option<usize> {
    SWATCHES.iter().position(|(key, _)| *key == name)
}
impl Groups {
    pub(crate) fn band(&self, key: &str) -> usize {
        self.colors
            .get(key)
            .and_then(|s| index(s))
            .unwrap_or(COORDINATOR_BAND)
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
        let mut usage = [0usize; SWATCHES.len()];
        usage[COORDINATOR_BAND] = usize::from(!self.pinned.is_empty());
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
    fn fill(&mut self, mut usage: [usize; SWATCHES.len()]) {
        for key in &self.order {
            if self.colors.contains_key(key) {
                continue;
            }
            let n = (0..SWATCHES.len())
                .min_by_key(|n| usage[*n])
                .unwrap_or_default();
            usage[n] += 1;
            self.colors.insert(key.clone(), SWATCHES[n].0.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::agents::Snapshot;
    use serde_json::json;

    #[test]
    fn old_eight_unchanged_and_coordinator_is_teal() {
        assert_eq!(SWATCHES.len(), 16);
        assert_eq!(SWATCHES[COORDINATOR_BAND], ("Teal", "#23867e"));
        assert_eq!(
            &SWATCHES[..8],
            &[
                ("Blue", "#4889d4"),
                ("Violet", "#a56bdb"),
                ("Ochre", "#b27b36"),
                ("Green", "#569737"),
                ("Pink", "#c831c8"),
                ("Indigo", "#747cdb"),
                ("Cyan", "#318fa8"),
                ("Teal", "#23867e"),
            ]
        );
        let names: Vec<_> = SWATCHES[8..].iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            [
                "Orange", "Yellow", "Lime", "Mint", "Sky", "Rose", "Grey", "Red"
            ]
        );
    }

    #[test]
    fn assigns_old_eight_then_new_eight_before_repeating() {
        let workspaces: Vec<_> = (0..17)
            .map(|i| json!({"workspace_id": format!("a{i:02}")}))
            .collect();
        let panes: Vec<_> = (0..17)
            .map(|i| json!({"workspace_id": format!("a{i:02}"), "tokens": {"role": "architect"}}))
            .collect();
        let data: Snapshot = serde_json::from_value(json!({
            "workspaces": workspaces,
            "panes": panes,
        }))
        .unwrap();
        let groups = Groups::resolve(&data, Groups::default());
        for (i, (name, _)) in SWATCHES.iter().enumerate() {
            assert_eq!(groups.colors[&format!("a{i:02}")], *name);
        }
        assert_eq!(groups.colors["a16"], "Blue");

        let mut saved = groups;
        saved.colors.insert("a00".into(), "Red".into());
        saved.colors.remove("a15");
        let resolved = Groups::resolve(&data, saved);
        assert_eq!(resolved.colors["a00"], "Red");
        assert_eq!(resolved.colors["a15"], "Blue");
    }

    #[test]
    fn fill_picks_first_free_old_colour_and_skips_coordinator_teal() {
        let workspaces: Vec<_> = (0..10)
            .map(|i| json!({"workspace_id": format!("a{i:02}")}))
            .collect();
        let panes: Vec<_> = (0..10)
            .map(|i| json!({"workspace_id": format!("a{i:02}"), "tokens": {"role": "architect"}}))
            .collect();
        let data: Snapshot = serde_json::from_value(json!({
            "workspaces": workspaces,
            "panes": panes,
        }))
        .unwrap();
        let mut saved = Groups::default();
        let used = [
            "Blue", "Ochre", "Green", "Pink", "Indigo", "Cyan", "Teal", "Orange", "Yellow",
        ];
        for (i, name) in used.iter().enumerate() {
            saved.colors.insert(format!("a{i:02}"), (*name).into());
        }
        let resolved = Groups::resolve(&data, saved);
        assert_eq!(resolved.colors["a09"], "Violet");

        let mut ws = vec![json!({"workspace_id": "coord"})];
        let mut ps = vec![json!({"workspace_id": "coord", "tokens": {"role": "coordinator"}})];
        for i in 0..8 {
            ws.push(json!({"workspace_id": format!("n{i:02}")}));
            ps.push(json!({"workspace_id": format!("n{i:02}"), "tokens": {"role": "architect"}}));
        }
        let coord_data: Snapshot =
            serde_json::from_value(json!({"workspaces": ws, "panes": ps})).unwrap();
        let coord_groups = Groups::resolve(&coord_data, Groups::default());
        assert_eq!(coord_groups.colors["n07"], "Orange");
    }
}
