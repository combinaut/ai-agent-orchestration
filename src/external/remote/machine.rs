use crate::{
    Provider, UsageSnapshot,
    domain::{
        pressure::{balance_limits, host_limits},
        remote::{
            agents::clean_text,
            machine::{MachineInputs, MachineSnapshot, WatcherHealth, project},
        },
        settings::Values,
    },
    external::{
        doctor,
        usage::alert,
        watch::{balance, machine as host_probe},
    },
    paths::Paths,
    watchers::slot_dir,
};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{ErrorKind, Read},
    path::Path,
    time::Duration,
};

const MAX_USAGE_CACHE_BYTES: usize = 4 * 1024 * 1024;
const HOST_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) fn collect(
    paths: &Paths,
    values: &Values,
    now_utc: u64,
) -> Result<MachineSnapshot, String> {
    let metrics = host_probe::host_within(HOST_TIMEOUT);
    collect_with_metrics(paths, values, &metrics, now_utc)
}

pub(crate) fn collect_with_metrics(
    paths: &Paths,
    values: &Values,
    metrics: &BTreeMap<&'static str, Option<f64>>,
    now_utc: u64,
) -> Result<MachineSnapshot, String> {
    verify_usage_cache(&paths.claude.usage_dir().join("usage-cache.json"))?;
    let providers = enabled_providers(values);
    let usage = UsageSnapshot::load_for(&paths.claude, &providers);
    let avoided = alert::avoided(
        &paths.claude.usage_dir().join("quota-alert.json"),
        &providers,
    );
    let limits = limit_map(values);
    let max_slots = max_slots(values);
    let slots = read_slots(&slot_dir(paths, values));
    if metrics.values().all(Option::is_none) && slots.is_none() {
        return Err("host metrics unavailable".into());
    }
    let watchers = read_watchers(paths, values);
    Ok(project(&MachineInputs {
        snapshot: &usage,
        providers: &providers,
        avoided: &avoided,
        metrics,
        limits: &limits,
        slots: slots.as_deref(),
        max_slots,
        watchers,
        now_utc,
    }))
}

fn verify_usage_cache(path: &Path) -> Result<(), String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("cannot open usage cache: {err}")),
    };
    let mut bytes = Vec::new();
    file.take(MAX_USAGE_CACHE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("cannot read usage cache: {err}"))?;
    if bytes.len() > MAX_USAGE_CACHE_BYTES {
        return Err("usage cache exceeds byte cap".into());
    }
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .map(|_| ())
        .map_err(|err| format!("damaged usage cache: {err}"))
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

fn read_slots(dir: &Path) -> Option<Vec<String>> {
    if !dir.exists() {
        return Some(Vec::new());
    }
    balance::live(dir).ok()
}

fn read_watchers(paths: &Paths, values: &Values) -> WatcherHealth {
    let finding = doctor::watcher_health_in(values, &paths.orch.state("watchers"));
    if finding.ok {
        return if finding.message.contains("disabled") {
            WatcherHealth::Disabled
        } else {
            WatcherHealth::Fresh
        };
    }
    let names = finding
        .message
        .split_once('(')
        .and_then(|(_, rest)| rest.rsplit_once(')'))
        .map_or_default(|(inner, _)| {
            inner
                .split(',')
                .map(|s| clean_text(s.trim(), 32))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        });
    WatcherHealth::Stale(names)
}

#[cfg(test)]
mod tests;
