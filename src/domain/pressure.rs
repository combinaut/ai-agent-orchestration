use crate::domain::settings::Values;

pub(crate) type Limit = (&'static str, &'static str, f64);

pub(crate) fn host_limits(cfg: &Values) -> Vec<Limit> {
    let n = |k: &str| cfg.get(k).and_then(|v| v.parse().ok()).unwrap_or_default();
    vec![
        ("free", "PRESSURE", n("ORCH_HOST_PRESSURE_MIN_PCT")),
        ("swap", "SWAP", n("ORCH_HOST_SWAP_MAX_MB")),
        ("procs", "PROCS", n("ORCH_HOST_PROCS_MAX")),
        ("files", "FILES", n("ORCH_HOST_FILES_MAX")),
        ("load", "LOAD", n("ORCH_HOST_LOAD_MAX")),
    ]
}

pub(crate) fn balance_limits(cfg: &Values) -> Vec<Limit> {
    let n = |k: &str| cfg.get(k).and_then(|v| v.parse().ok()).unwrap_or_default();
    vec![
        ("load5", "LOAD5", 20.),
        ("slots", "SLOTS", n("ORCH_HEAVY_SLOTS_MAX")),
        ("heavy", "HEAVYWT", 4.),
        ("free", "MEMFREE", 30.),
    ]
}

pub(crate) fn exceeds(key: &str, v: f64, limit: f64) -> bool {
    if key == "free" { v < limit } else { v > limit }
}
pub(crate) fn flag(key: &str, v: f64, limit: f64, ratio: f64) -> Option<String> {
    let lower = key == "free";
    if !exceeds(key, v, limit) {
        return None;
    }
    let band = if lower { limit / v } else { v / limit };
    let step = match key {
        "swap" => 1000.,
        "files" => 10000.,
        "load5" => 10.,
        "slots" => return Some(format!("0:{v}")),
        _ => f64::INFINITY,
    };
    Some(format!(
        "{}:{}",
        band.log(ratio).floor(),
        (v / step).floor()
    ))
}
