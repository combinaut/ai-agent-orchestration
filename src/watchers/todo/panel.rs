use super::{BTreeMap, Path, Result, State, Status, watch};
use crate::external::todo::Labels;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs};
fn age(seconds: i64) -> String {
    match seconds {
        ..60 => "now".into(),
        60..3600 => format!("{}m", seconds / 60),
        3600..86400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86400),
    }
}
pub(super) fn save(
    path: &Path,
    out: &Path,
    state: &State,
    rows: &BTreeMap<String, Status>,
    now: i64,
    labels: &Labels,
) -> Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    let _lock = watch::lock(
        parent,
        &path.file_name().unwrap_or_default().to_string_lossy(),
    )?;
    let mut data = load(path)?;
    let dismissed = hidden(&data, state);
    let mut parked = rows
        .iter()
        .filter(|(_, s)| matches!(s, Status::Parked))
        .map(|(k, _)| k.clone())
        .collect::<BTreeSet<_>>();
    retain_parked(&data, rows, &mut parked);
    let mut lines = render(&mut data, state, now, &parked, &dismissed, labels);
    sync_links(&mut data, state);
    data["dismissed"] = json!(dismissed);
    data["parked_sources"] = json!(parked);
    watch::atomic(path, &serde_json::to_vec(&data)?)?;
    if lines.is_empty() {
        lines.push("Nothing waits on you.".into());
    }
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir)?;
    }
    watch::atomic(out, format!("{}\n", lines.join("\n")).as_bytes())
}
fn data_time(state: &State, key: &str) -> i64 {
    state.since.get(key).copied().unwrap_or_default()
}

fn render(
    data: &mut Value,
    state: &State,
    now: i64,
    parked: &BTreeSet<String>,
    dismissed: &BTreeSet<String>,
    labels: &Labels,
) -> Vec<String> {
    data["items"] = json!({});
    let generations = data["first_seen"].take();
    data["first_seen"] = json!({});
    let mut lines = vec![];
    let mut previous = "";
    for key in state.active.keys() {
        let Some((source, text)) = key.split_once('\0') else {
            continue;
        };
        let seen = data_time(state, key);
        data["items"][key] = json!({"id":key,"source":source,"text":text});
        data["first_seen"][key] = if generations[key].is_number() {
            generations[key].clone()
        } else {
            seen.into()
        };
        if dismissed.contains(key)
            || parked.contains(source)
            || state.since.contains_key(&format!("closed:{key}"))
        {
            continue;
        }
        if source != previous {
            lines.push(format!("\n{}", labels.heading(source)));
            previous = source;
        }
        lines.push(format!("- [{}] {text}", age(now - seen)));
    }

    lines
}
pub(super) fn load(path: &Path) -> Result<Value> {
    if path.try_exists()? {
        read_state(path)
    } else {
        Ok(json!({}))
    }
}
pub(super) fn read_state(path: &Path) -> Result<Value> {
    let bytes = watch::read_bytes(path, 8 * 1024 * 1024)?;
    Ok(serde_json::to_value(crate::external::todo::decode_state(
        path, &bytes,
    ))?)
}
fn hidden(data: &Value, state: &State) -> BTreeSet<String> {
    let mut dismissed = data["dismissed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|k| state.active.contains_key(*k))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    if let Some(items) = data["items"].as_object() {
        dismissed.extend(crate::domain::todo::live::answered(
            items.keys(),
            state.active.keys(),
        ));
    }
    for id in state.active.keys() {
        if state.since.contains_key(&format!("pending:{id}"))
            || state.since.contains_key(&format!("closed:{id}"))
        {
            dismissed.insert(id.clone());
        }
        if state.since.contains_key(&format!("reopen:{id}"))
            || state.since.contains_key(&format!("discard:{id}"))
        {
            dismissed.remove(id);
        }
    }
    dismissed
}

pub(super) fn restore(data: &Value, next: &mut State) {
    let dismissed = hidden(data, next);
    for id in next.active.keys() {
        if dismissed.contains(id) && data["closed_links"][id].is_null() {
            next.since.insert(format!("hidden:{id}"), 1);
        }
        if let Some(t) = data["first_seen"][id]
            .as_f64()
            .and_then(|n| std::time::Duration::try_from_secs_f64(n).ok())
            .and_then(|v| i64::try_from(v.as_secs()).ok())
        {
            next.since.insert(id.clone(), t);
        }
    }
}
fn sync_links(data: &mut Value, state: &State) {
    let mut links = json!({});
    let mut closed = json!({});
    for (id, text) in &state.active {
        let Some(url) = super::links::url(text) else {
            continue;
        };
        if state.since.contains_key(&format!("closed:{id}")) {
            closed[id] = json!(url);
        }
        if let Some(entry) = state.before["links"]
            .get(&url)
            .or_else(|| data["links"].get(&url))
        {
            links[&url] = entry.clone();
        }
    }
    data["links"] = links;
    data["closed_links"] = closed;
}

fn retain_parked(data: &Value, rows: &BTreeMap<String, Status>, parked: &mut BTreeSet<String>) {
    let down = rows
        .keys()
        .any(|k| Path::new(k).extension().is_none_or(|e| e != "md"));
    for source in data["parked_sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if down || matches!(rows.get(source), Some(Status::Unreadable)) {
            parked.insert(source.into());
        }
    }
}
