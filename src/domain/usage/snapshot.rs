use super::{Account, Cache, Cost, Provider, Window, accounts, ledger};
use jiff::{Timestamp, tz::TimeZone};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Display state separate from the shared provider cache.
#[derive(Default, Clone)]
pub struct UsageSnapshot {
    limits: BTreeMap<Provider, Vec<Window>>,
    /// Weekly closed-session costs.
    pub costs: Option<Vec<Cost>>,
    /// Claude plan and identity.
    pub claude: Account,
    /// Codex plan and identity.
    pub codex: Account,
    /// Account-specific Claude models.
    pub scoped: Vec<Window>,
}

fn same(a: &Window, b: &Window) -> bool {
    if a.bucket.as_deref().is_some_and(|id| !id.is_empty()) {
        a.bucket == b.bucket && a.duration == b.duration
    } else {
        a.label == b.label
    }
}

fn missing(previous: &[Window], reported: &[Window]) -> Vec<Window> {
    previous
        .iter()
        .filter(|w| !reported.iter().any(|r| same(w, r)))
        .map(|w| Window {
            used: None,
            reset: None,
            observed: None,
            ..w.clone()
        })
        .collect()
}

fn hide_idle(items: &mut Vec<Window>) {
    let groups: BTreeSet<_> = items
        .iter()
        .filter(|w| w.used != Some(0.) || w.reset.is_some())
        .filter_map(|w| w.group.clone())
        .collect();
    items.retain(|w| w.group.as_ref().is_none_or(|g| groups.contains(g)));
}

impl UsageSnapshot {
    #[cfg(feature = "remote")]
    pub(crate) fn overview(mut limits: BTreeMap<Provider, Vec<Window>>, now: f64) -> Self {
        for (provider, windows) in &mut limits {
            windows.retain(|w| w.current(now));
            if *provider == Provider::Gemini {
                hide_idle(windows);
            }
        }
        Self {
            limits,
            ..Self::default()
        }
    }

    /// Builds the first display from current cached readings and local facts.
    #[must_use]
    pub fn saved(
        data: &Value,
        config: &Value,
        ledger: Option<&str>,
        now: Timestamp,
        tz: TimeZone,
    ) -> Self {
        let at = now.as_duration().as_secs_f64();
        let cache = Cache::parse(data);
        let limits = Provider::ALL
            .into_iter()
            .map(|p| {
                let mut items = cache
                    .limits(p)
                    .iter()
                    .filter(|w| w.current(at))
                    .cloned()
                    .collect();
                if p == Provider::Gemini {
                    hide_idle(&mut items);
                }
                (p, items)
            })
            .collect();
        Self {
            limits,
            costs: ledger.and_then(|s| ledger::weekly(s, now, tz)),
            claude: accounts::claude(config),
            scoped: accounts::scoped(config, at),
            codex: Account::default(),
        }
    }

    pub(crate) fn merge(&mut self, mut next: Self) {
        self.claude = next.claude;
        self.costs = next.costs;
        self.scoped = next.scoped;
        for p in Provider::ALL {
            self.replace(p, next.limits.remove(&p).unwrap_or_default());
        }
    }

    /// Retains missing detail rows as unknown and hides inactive secondary AGY groups.
    pub fn refresh(&mut self, data: &Value) {
        let cache = Cache::parse(data);
        for p in Provider::ALL {
            self.replace(p, cache.limits(p).to_vec());
        }
    }

    fn replace(&mut self, p: Provider, mut rows: Vec<Window>) {
        let previous = self.limits.entry(p).or_default();
        rows.extend(missing(previous, &rows));
        if p == Provider::Gemini {
            hide_idle(&mut rows);
        }
        *previous = rows;
    }

    /// Returns provider rows with placeholders for required overview windows.
    #[must_use]
    pub fn rows(&self, p: Provider, overview: bool) -> Vec<Window> {
        let labels: &[&str] = if p == Provider::Gemini {
            &[super::FIVE_HOUR, super::WEEKLY]
        } else {
            &[super::WEEKLY]
        };
        let items = self.limits.get(&p).map_or(&[][..], Vec::as_slice);
        let mut rows = if overview { Vec::new() } else { items.to_vec() };
        for &label in labels {
            match items.iter().rev().find(|w| w.label == label) {
                Some(w) if overview => rows.push(w.clone()),
                None => rows.push(Window {
                    label: label.into(),
                    ..Window::default()
                }),
                _ => {}
            }
        }
        rows
    }
}
