mod sources;
use super::reading::Reading;
use crate::{
    Provider, UsageSnapshot,
    domain::{
        pressure::{balance_limits, host_limits},
        remote::machine::{MachineInputs, MachineSnapshot, WatcherHealth, project},
        settings::Values,
    },
    external::watch::machine as host_probe,
    paths::Paths,
    watchers::slot_dir,
};
use std::{collections::BTreeMap, time::Duration};
type Failures = Vec<(&'static str, u64)>;

#[derive(Default)]
pub(crate) struct Readings {
    usage: Reading<UsageSnapshot>,
    slots: Reading<Vec<String>>,
    watchers: Reading<WatcherHealth>,
    host: BTreeMap<&'static str, Reading<f64>>,
}

impl Readings {
    pub(crate) fn collect(&mut self, paths: &Paths, values: &Values, now: u64) -> MachineSnapshot {
        let metrics = host_probe::host_within(Duration::from_millis(350));
        self.collect_with_metrics(paths, values, &metrics, now)
    }
    fn collect_with_metrics(
        &mut self,
        paths: &Paths,
        values: &Values,
        metrics: &host_probe::Metrics,
        now: u64,
    ) -> MachineSnapshot {
        let mut failures = vec![];
        let providers = enabled_providers(values);
        let dir = paths.claude.usage_dir();
        let file = dir.join("usage-cache.json");
        let slots_dir = slot_dir(paths, values);
        let host = self.metrics(metrics, now, &mut failures);
        let watchers = self.health(paths, values, now, &mut failures);
        let fallback = UsageSnapshot::default();
        let snapshot = optional(
            &mut self.usage,
            &file,
            "AI usage",
            now,
            &mut failures,
            sources::usage,
        )
        .unwrap_or(&fallback);
        let slots = read_slots(&mut self.slots, &slots_dir, now, &mut failures);
        let mut result = project(&MachineInputs {
            snapshot,
            providers: &providers,
            avoided: &sources::avoided(&dir, &providers, now),
            metrics: &host,
            limits: &limit_map(values),
            slots: slots.map(Vec::as_slice),
            max_slots: max_slots(values),
            watchers,
            now_utc: now,
        });
        result.failures = failures;
        result
    }
    fn metrics(
        &mut self,
        metrics: &host_probe::Metrics,
        now: u64,
        failures: &mut Failures,
    ) -> host_probe::Metrics {
        let mut out = BTreeMap::new();
        for (key, name) in [
            ("free", "Memory"),
            ("load", "Load"),
            ("load5", "Five-minute load"),
            ("swap", "Swap"),
            ("files", "Open files"),
            ("procs", "Processes"),
        ] {
            let value = metrics.get(key).copied().flatten().filter(|v| {
                v.is_finite()
                    && *v >= 0.
                    && (key != "free" || *v <= 100.)
                    && (key != "procs" || *v > 0.)
            });
            let value = self
                .host
                .entry(key)
                .or_default()
                .update(value, name, now, failures);
            out.insert(key, value.copied());
        }
        out
    }
    fn health(
        &mut self,
        paths: &Paths,
        values: &Values,
        now: u64,
        failures: &mut Failures,
    ) -> WatcherHealth {
        let health = sources::watchers(paths, values, now);
        if health == WatcherHealth::Unavailable && matches!(self.watchers, Reading::Initial) {
            return health;
        }
        let live = matches!(health, WatcherHealth::Fresh | WatcherHealth::Disabled);
        self.watchers.update(
            live.then(|| health.clone()),
            "Watcher heartbeats",
            now,
            failures,
        );
        if health == WatcherHealth::Unavailable {
            return WatcherHealth::Stale(vec![]);
        }
        health
    }
}

fn optional<'a, T>(
    reading: &'a mut Reading<T>,
    path: &std::path::Path,
    name: &'static str,
    now: u64,
    failures: &mut Failures,
    load: impl FnOnce(&std::path::Path, u64) -> Option<T>,
) -> Option<&'a T> {
    if matches!(reading, Reading::Initial) && matches!(path.try_exists(), Ok(false)) {
        return None;
    }
    reading.update(load(path, now), name, now, failures)
}
fn enabled_providers(values: &Values) -> Vec<Provider> {
    let names = values
        .get("ORCH_PROVIDERS")
        .map_or("claude,codex,gemini", String::as_str);
    Provider::enabled(names)
}

fn limit_map(values: &Values) -> BTreeMap<&'static str, f64> {
    host_limits(values)
        .into_iter()
        .map(|(k, _, lim)| (k, lim))
        .collect()
}

fn max_slots(values: &Values) -> usize {
    balance_limits(values)
        .into_iter()
        .find(|(k, _, _)| *k == "slots")
        .map_or(4, |(_, _, lim)| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                lim.round().max(0.0) as usize
            }
        })
}

fn read_slots<'a>(
    reading: &'a mut Reading<Vec<String>>,
    dir: &std::path::Path,
    now: u64,
    failures: &mut Failures,
) -> Option<&'a Vec<String>> {
    optional(reading, dir, "Heavy test runs", now, failures, |dir, _| {
        sources::slots(dir)
    })
}

#[cfg(test)]
mod tests;
