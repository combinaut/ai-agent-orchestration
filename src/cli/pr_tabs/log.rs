use crate::external::pr_tabs::log_path;
use serde_json::{Map, Value, json};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

const LOG_BYTES: u64 = 256 * 1024;

pub(super) fn record(request: &Value, reply: &Value) {
    let mut summary = json!({"time": jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%z").to_string(),
        "type": request["type"]});
    if reply["ok"] != true {
        summary["error"] = reply["error"].clone();
    } else if let Some(prs) = reply["prs"].as_object() {
        let states: Map<_, _> = prs
            .iter()
            .map(|(key, node)| (key.clone(), node["state"].clone()))
            .collect();
        summary["states"] = json!(states);
    } else if let Some(panes) = reply["panes"].as_object() {
        summary["found"] = json!(panes.values().filter(|p| p.is_object()).count());
    } else if let Some(pane) = reply.get("pane") {
        summary["pane"] = pane.clone();
    } else {
        summary["hits"] = json!(reply["prs"].as_array().map_or(0, Vec::len));
    }
    let _ = append(&log_path(), &format!("{summary}\n"));
}

fn append(path: &Path, entry: &str) -> io::Result<()> {
    let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) else {
        return Ok(());
    };
    if entry.len() as u64 > LOG_BYTES {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    if fs::metadata(path).is_ok_and(|meta| meta.len() + entry.len() as u64 > LOG_BYTES) {
        let mut previous = path.as_os_str().to_owned();
        previous.push(".1");
        fs::rename(path, previous)?;
    }
    File::options()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(entry.as_bytes())
}
