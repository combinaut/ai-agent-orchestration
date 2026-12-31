use crate::domain::{agents::name_format::NameFormat, open_work::owners::Owners};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const GRACE_SECONDS: u64 = 60;

pub(crate) struct Roster {
    pub names: Owners,
    pub workspaces: BTreeMap<String, String>,
    pub format: NameFormat,
}

impl Roster {
    pub(crate) fn owner<'a>(&'a self, source: &'a str) -> Option<&'a str> {
        let stem = source.strip_suffix(".md")?;
        if super::view::is_workspace_file(source) {
            return self
                .workspaces
                .contains_key(stem)
                .then(|| &stem["workspace-".len()..]);
        }
        self.names.names.get(stem).map(String::as_str)
    }

    fn absent(&self, source: &str) -> bool {
        let Some(stem) = source.strip_suffix(".md") else {
            return false;
        };
        if super::view::is_workspace_file(source) {
            return self.owner(source).is_none();
        }
        self.format.identify(stem).is_some() && !self.names.contains(stem)
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Presence {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub absent_since: BTreeMap<String, u64>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub inactive_sources: BTreeSet<String>,
}

impl Presence {
    pub(crate) fn observe<'a>(
        &mut self,
        sources: impl Iterator<Item = &'a str>,
        roster: Option<&Roster>,
        now: u64,
    ) {
        let previous = std::mem::take(&mut self.absent_since);
        self.inactive_sources.clear();
        let Some(roster) = roster else { return };
        for source in sources.filter(|source| roster.absent(source)) {
            let since = previous.get(source).copied().unwrap_or(now).min(now);
            self.absent_since.insert(source.into(), since);
            if now - since >= GRACE_SECONDS {
                self.inactive_sources.insert(source.into());
            }
        }
    }

    pub(crate) fn visible_wait(&self, source: &str, text: &str) -> bool {
        text.starts_with(super::follow::PANE) || self.visible(source)
    }

    pub(crate) fn visible(&self, source: &str) -> bool {
        !self.inactive_sources.contains(source)
    }
}

#[test]
fn repeated_absence_and_replacement_in_the_same_workspace() {
    let mut roster = Roster {
        names: Owners::default(),
        workspaces: BTreeMap::new(),
        format: NameFormat::default(),
    };
    let mut presence = Presence::default();
    let source = "workspace-w1.md";
    for (now, visible) in [(10, true), (69, true), (70, false)] {
        presence.observe(std::iter::once(source), Some(&roster), now);
        assert_eq!(presence.visible(source), visible);
    }
    roster
        .workspaces
        .insert("workspace-w1".into(), "successor".into());
    presence.observe(std::iter::once(source), Some(&roster), 71);
    assert!(presence.visible(source));
    assert!(presence.absent_since.is_empty());
}
