use super::{
    BarLevel, HostMetric, LimitBar, MAX_SLOTS_SHOWN,
    format::{fmt_int, fmt_mb, pct_u8},
};
use crate::domain::remote::{agents::clean_text, todo::stable_id};
use std::collections::BTreeMap;

const MAX_SLOT_NAME: usize = 48;

pub(super) fn project_slots(slots: Option<&[String]>) -> (Vec<String>, usize) {
    let Some(list) = slots else {
        return (Vec::new(), 0);
    };
    let shown = list
        .iter()
        .take(MAX_SLOTS_SHOWN)
        .map(|s| clean_text(s.trim(), MAX_SLOT_NAME))
        .filter(|s| !s.is_empty())
        .collect();
    (shown, list.len().saturating_sub(MAX_SLOTS_SHOWN))
}

pub(super) fn project_host(
    metrics: &BTreeMap<&'static str, Option<f64>>,
    limits: &BTreeMap<&'static str, f64>,
    slots: Option<&[String]>,
    max_slots: usize,
) -> Vec<HostMetric> {
    let m = |k: &str| metrics.get(k).copied().flatten();
    let lim = |k: &str| limits.get(k).copied().unwrap_or_default();
    let load5 = m("load5").map_or_else(String::new, |v| format!("5m load {v:.1}"));
    vec![
        memory_metric(m("free"), lim("free")),
        upper_metric(
            "swap",
            "Swap",
            m("swap"),
            lim("swap"),
            fmt_mb,
            String::new(),
        ),
        upper_metric("load", "Load (1m)", m("load"), lim("load"), fmt_one, load5),
        upper_metric(
            "files",
            "Open files",
            m("files"),
            lim("files"),
            fmt_int,
            String::new(),
        ),
        upper_metric(
            "procs",
            "Processes",
            m("procs"),
            lim("procs"),
            fmt_int,
            String::new(),
        ),
        slots_metric(slots.map(<[String]>::len), max_slots),
    ]
}

fn fmt_one(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.1}")
    }
}

fn memory_metric(free: Option<f64>, min_free: f64) -> HostMetric {
    let (value_text, bar) = match free {
        None => ("Unavailable".into(), None),
        Some(v) if min_free > 0.0 && min_free < 100.0 => {
            let pct = pct_u8((100.0 - v) / (100.0 - min_free) * 100.0);
            let level = bar_level("free", v, min_free);
            (
                format!("{v:.0}% free · warns below {min_free:.0}%"),
                Some(LimitBar { pct, level }),
            )
        }
        Some(v) => (format!("{v:.0}% free"), None),
    };
    HostMetric {
        id: stable_id("m", "free"),
        label: "Memory".into(),
        value_text,
        detail_text: String::new(),
        bar,
    }
}

fn upper_metric(
    key: &str,
    label: &str,
    value: Option<f64>,
    limit: f64,
    fmt: fn(f64) -> String,
    detail_text: String,
) -> HostMetric {
    let (value_text, bar) = match value {
        None => ("Unavailable".into(), None),
        Some(v) if limit > 0.0 => {
            let pct = pct_u8(v / limit * 100.0);
            let level = bar_level(key, v, limit);
            (
                format!("{} · warns above {}", fmt(v), fmt(limit)),
                Some(LimitBar { pct, level }),
            )
        }
        Some(v) => (fmt(v), None),
    };
    HostMetric {
        id: stable_id("m", key),
        label: label.into(),
        value_text,
        detail_text,
        bar,
    }
}

fn slots_metric(used: Option<usize>, max_slots: usize) -> HostMetric {
    let (value_text, bar) = match used {
        None => ("Unavailable".into(), None),
        Some(n) if max_slots > 0 => {
            #[allow(clippy::cast_precision_loss)]
            let pct = pct_u8((n as f64 / max_slots as f64) * 100.0);
            #[allow(clippy::cast_precision_loss)]
            let level = bar_level("slots", n as f64, max_slots as f64);
            (
                format!("{n} of {max_slots} · warns above {max_slots}"),
                Some(LimitBar { pct, level }),
            )
        }
        Some(n) => (format!("{n} running"), None),
    };
    HostMetric {
        id: stable_id("m", "slots"),
        label: "Heavy test runs".into(),
        value_text,
        detail_text: String::new(),
        bar,
    }
}

fn bar_level(key: &str, v: f64, limit: f64) -> BarLevel {
    if crate::domain::pressure::exceeds(key, v, limit) {
        BarLevel::Over
    } else {
        BarLevel::Normal
    }
}
