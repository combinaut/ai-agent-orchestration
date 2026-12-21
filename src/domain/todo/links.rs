use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Last known GitHub target status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resolution {
    /// Still actionable.
    Open,
    /// Closed and eligible for reopening.
    Closed,
    /// Permanently merged.
    Merged,
    /// Lookup unavailable.
    Unknown,
}

/// One result in the generator's link cache.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Checked {
    /// Status at lookup time.
    pub state: Resolution,
    /// Epoch seconds of lookup.
    pub at: f64,
}

impl Checked {
    fn reusable(self, now: f64, recheck: bool) -> bool {
        self.state == Resolution::Merged
            || ((self.state != Resolution::Closed || recheck) && now - self.at < 300.)
    }
}

/// Bounded lookup plan for one watcher pass.
pub struct Lookups<'a> {
    pending: std::vec::IntoIter<&'a str>,
    /// Reusable results, restricted to current targets.
    pub cached: BTreeMap<&'a str, Checked>,
}

impl<'a> Lookups<'a> {
    /// Prioritizes never-checked targets, then oldest results.
    #[must_use]
    pub fn new(
        visible: &[&'a str],
        closed: &[&'a str],
        known: &BTreeMap<String, Checked>,
        now: f64,
    ) -> Self {
        let mut seen = BTreeSet::new();
        let mut urls = visible
            .iter()
            .copied()
            .filter(|url| seen.insert(*url))
            .collect::<Vec<_>>();
        let rechecks = closed
            .iter()
            .copied()
            .filter(|url| !seen.contains(url))
            .collect::<BTreeSet<_>>();
        urls.extend(&rechecks);
        let mut cached = BTreeMap::new();
        urls.retain(|url| {
            let Some(entry) = known.get(*url) else {
                return true;
            };
            if !entry.reusable(now, rechecks.contains(url)) {
                return true;
            }
            cached.insert(*url, *entry);
            false
        });
        urls.sort_by(|a, b| age_key(known, a).total_cmp(&age_key(known, b)));
        urls.truncate(5);
        Self {
            pending: urls.into_iter(),
            cached,
        }
    }

    /// Supplies the next URL and timeout in seconds for a sequential lookup.
    pub fn take(&mut self, elapsed: f64) -> Option<(&'a str, f64)> {
        if elapsed >= 10. {
            return None;
        }
        Some((self.pending.next()?, (10. - elapsed).max(0.1)))
    }
}

fn age_key(known: &BTreeMap<String, Checked>, url: &str) -> f64 {
    known.get(url).map_or(-1., |entry| entry.at)
}

/// Change after receiving a target status.
#[derive(Debug, PartialEq, Eq)]
pub enum LinkAction {
    /// No change to visibility.
    Keep,
    /// Hand off the feed event before dismissing.
    Announce,
    /// Restore an item auto-closed on a closed target.
    Reopen,
}

impl Resolution {
    /// Chooses an action for a visible wait or a closed-link recheck.
    #[must_use]
    pub fn action(self, recheck: bool, parked: bool) -> LinkAction {
        if parked {
            return LinkAction::Keep;
        }
        match (self, recheck) {
            (Self::Open, true) => LinkAction::Reopen,
            (Self::Merged | Self::Closed, false) => LinkAction::Announce,
            _ => LinkAction::Keep,
        }
    }
}
