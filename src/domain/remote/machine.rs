mod format;
mod host;
mod types;

use crate::{
    Pace, Provider, UsageSnapshot, Window,
    domain::{
        remote::{agents::clean_text, todo::stable_id},
        usage::pace,
    },
};
use format::{pct_u8, provider_title};
use std::collections::BTreeMap;
pub(crate) use types::{
    BarLevel, HostMetric, LimitBar, MachineSnapshot, MachineStatus, UsageRow, WatcherHealth,
};

pub(crate) const MAX_SLOTS_SHOWN: usize = 8;

pub(crate) struct MachineInputs<'a> {
    pub snapshot: &'a UsageSnapshot,
    pub providers: &'a [Provider],
    pub avoided: &'a [(Provider, f64)],
    pub metrics: &'a BTreeMap<&'static str, Option<f64>>,
    pub limits: &'a BTreeMap<&'static str, f64>,
    pub slots: Option<&'a [String]>,
    pub max_slots: usize,
    pub watchers: WatcherHealth,
    pub now_utc: u64,
}

pub(crate) fn project(inputs: &MachineInputs<'_>) -> MachineSnapshot {
    let usage = project_usage(inputs);
    let (active_slots, slots_omitted) = host::project_slots(inputs.slots);
    let host = host::project_host(
        inputs.metrics,
        inputs.limits,
        inputs.slots,
        inputs.max_slots,
    );
    MachineSnapshot {
        rev: 0,
        captured_utc: inputs.now_utc,
        status: MachineStatus::Live,
        failures: vec![],
        usage,
        host,
        active_slots,
        omitted: 0,
        slots_omitted,
        watchers: inputs.watchers.clone(),
    }
}

fn project_usage(inputs: &MachineInputs<'_>) -> Vec<UsageRow> {
    #[allow(clippy::cast_precision_loss)]
    let now_f64 = inputs.now_utc as f64;
    inputs
        .providers
        .iter()
        .copied()
        .flat_map(|provider| {
            let avoided = avoided_stamp(inputs.avoided, provider);
            inputs
                .snapshot
                .rows(provider, true)
                .into_iter()
                .map(move |win| project_usage_row(provider, &win, now_f64, avoided))
        })
        .collect()
}

fn avoided_stamp(avoided: &[(Provider, f64)], provider: Provider) -> Option<u64> {
    avoided
        .iter()
        .find(|(p, _)| *p == provider)
        .and_then(|(_, ts)| to_epoch_u64(*ts))
}

fn to_epoch_u64(ts: f64) -> Option<u64> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (ts.is_finite() && ts > 0.0).then_some(ts as u64)
}

fn project_usage_row(
    provider: Provider,
    win: &Window,
    now_f64: f64,
    avoided_until_utc: Option<u64>,
) -> UsageRow {
    let key = format!("{}:{}", provider.name(), win.label);
    let (value_text, pace_text, bar) = match win.used {
        Some(used) => {
            let pct = pct_u8(used);
            let info = pace::summary(win, now_f64, 20);
            let level = match info.status {
                Pace::Short => BarLevel::Over,
                Pace::Tight => BarLevel::Warn,
                Pace::Good | Pace::Unknown => BarLevel::Normal,
            };
            (
                format!("{used:.1}% used · {:.1}% left", 100.0 - used),
                clean_text(&info.text, 96),
                Some(LimitBar { pct, level }),
            )
        }
        None => ("Unknown".into(), "No recent reading".into(), None),
    };
    UsageRow {
        id: stable_id("u", &key),
        provider: provider_title(provider).into(),
        window_label: clean_text(&win.label, 32),
        value_text,
        pace_text,
        reset_utc: win.reset.and_then(to_epoch_u64),
        avoided_until_utc,
        bar,
    }
}

pub(crate) fn unavailable(since_utc: u64) -> MachineSnapshot {
    MachineSnapshot {
        rev: 0,
        captured_utc: since_utc,
        status: MachineStatus::Unavailable { since_utc },
        failures: vec![],
        usage: Vec::new(),
        host: Vec::new(),
        active_slots: Vec::new(),
        omitted: 0,
        slots_omitted: 0,
        watchers: WatcherHealth::Unavailable,
    }
}

#[cfg(test)]
pub(crate) fn empty(now_utc: u64) -> MachineSnapshot {
    MachineSnapshot {
        status: MachineStatus::Live,
        ..unavailable(now_utc)
    }
}

pub(crate) fn mark_stale(prev: &MachineSnapshot, now_utc: u64) -> MachineSnapshot {
    let last_ok_utc = match prev.status {
        MachineStatus::Live => prev.captured_utc,
        MachineStatus::Stale { last_ok_utc } => last_ok_utc,
        MachineStatus::Unavailable { since_utc } => return unavailable(since_utc),
    };
    let mut copy = prev.clone();
    copy.captured_utc = now_utc;
    copy.status = MachineStatus::Stale { last_ok_utc };
    copy
}

impl MachineSnapshot {
    pub(crate) fn is_stale(&self) -> bool {
        !self.failures.is_empty() || !matches!(self.status, MachineStatus::Live)
    }

    pub(crate) fn same_view(&self, other: &Self) -> bool {
        self.captured_utc / 60 == other.captured_utc / 60
            && self.status == other.status
            && self.failures == other.failures
            && self.usage == other.usage
            && self.host == other.host
            && self.active_slots == other.active_slots
            && self.slots_omitted == other.slots_omitted
            && self.watchers == other.watchers
    }
}

#[cfg(test)]
mod tests;
