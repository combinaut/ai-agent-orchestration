use super::{Paths, Value, bucket, json, watch};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
const MAX: u64 = 256 * 1024;
fn indexed(home: &Path, now: i64) -> Option<Vec<PathBuf>> {
    let db = watch::sensors::database(home)?;
    let mut q=db.prepare("SELECT rollout_path FROM threads WHERE archived=0 AND updated_at>=? ORDER BY updated_at DESC LIMIT 48").ok()?;
    q.query_map([now - 21600], |r| r.get::<_, String>(0).map(PathBuf::from))
        .ok()?
        .collect::<rusqlite::Result<_>>()
        .ok()
}
fn recent(root: &Path, now: i64) -> Vec<PathBuf> {
    let mut rows = [now, now - 86400]
        .into_iter()
        .filter_map(|at| jiff::Timestamp::from_second(at).ok())
        .map(|stamp| {
            stamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y/%m/%d")
                .to_string()
        })
        .flat_map(|date| watch::files(&root.join(date)).unwrap_or_default())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect::<Vec<_>>();
    rows.sort_unstable_by(|a, b| b.cmp(a));
    rows.truncate(48);
    rows
}
fn tail(path: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let offset = f.metadata().ok()?.len().saturating_sub(MAX);
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut data = vec![];
    f.take(MAX).read_to_end(&mut data).ok()?;
    Some(data)
}
pub(super) fn limits(paths: &Paths, now: i64) -> Vec<Value> {
    let home = std::env::var_os("CODEX_HOME")
        .map_or_else(|| paths.claude.home().join(".codex"), PathBuf::from);
    let Ok(root) = home.join("sessions").canonicalize() else {
        return vec![];
    };
    let mut latest = BTreeMap::new();
    for path in indexed(&home, now)
        .filter(|rows| !rows.is_empty())
        .unwrap_or_else(|| recent(&root, now))
    {
        let Some(bytes) = path
            .canonicalize()
            .ok()
            .filter(|p| p.starts_with(&root))
            .and_then(|p| tail(&p))
        else {
            continue;
        };
        sample(&bytes, now, &mut latest);
    }
    latest
        .into_iter()
        .flat_map(|(id, (at, rates))| bucket(&id, &rates, at))
        .collect()
}
fn sample(bytes: &[u8], now: i64, latest: &mut BTreeMap<String, (i64, Value)>) {
    for row in bytes.split(|b| *b == b'\n') {
        let Ok(event) = serde_json::from_slice::<Value>(row) else {
            continue;
        };
        let Some(stamp) = event["timestamp"]
            .as_str()
            .and_then(|v| v.parse::<jiff::Timestamp>().ok())
        else {
            continue;
        };
        let at = stamp.as_second();
        let rates = &event["payload"]["rate_limits"];
        if event["payload"]["type"] != "token_count"
            || !rates.is_object()
            || !(0..=21600).contains(&(now - at))
        {
            continue;
        }
        let id = rates["limit_id"].as_str().unwrap_or("codex");
        if latest.get(id).is_some_and(|v| v.0 >= at) || latest.len() >= 100 {
            continue;
        }
        let window = |v: &Value| json!({"usedPercent":v["used_percent"],"windowDurationMins":v["window_minutes"],"resetsAt":v["resets_at"]});
        latest.insert(id.into(),(at,json!({"limitName":rates["limit_name"],"primary":window(&rates["primary"]),"secondary":window(&rates["secondary"])})));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expired_rollout_is_excluded() {
        let data=br#"{"timestamp":"1970-01-01T00:00:01Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":30,"window_minutes":300}}}}"#;
        let mut latest = BTreeMap::new();
        sample(data, 21602, &mut latest);
        assert!(latest.is_empty());
        sample(data, 21601, &mut latest);
        assert_eq!(latest["codex"].1["primary"]["usedPercent"], 30);
    }
}
