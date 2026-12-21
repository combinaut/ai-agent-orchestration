use crate::{
    domain::statusline::Prompt,
    external::{paths::ClaudePaths, publish, settings},
};
use std::{env, fs, path::Path};
mod git;
pub(crate) use git::repository;

fn safe(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && !s.contains(['/', '\\', '\0'])
        && !s.contains(char::is_whitespace)
}
fn save(path: &Path, value: &str) {
    if publish::write(path, &format!("{value}\n")).is_err() {
        eprintln!("statusline: cannot write {}", path.display());
    }
}
fn sensor(path: &Path, value: &serde_json::Value, remove: bool) {
    let text = match value {
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    if !text.is_empty() {
        save(path, &text);
    } else if remove {
        let _ = fs::remove_file(path);
    }
}
pub(crate) fn publish(root: &Path, p: &Prompt) {
    let Some(id) = p.0["session_id"].as_str().filter(|s| safe(s)) else {
        return;
    };
    let dir = root.join("context-usage");
    let ctx = &p.0["context_window"];
    sensor(&dir.join(id), &ctx["remaining_percentage"], false);
    if let Some(n) = p.tokens() {
        save(&dir.join(format!("{id}.tokens")), &n.to_string());
    }
    let usage = p.usage();
    if usage.as_object().is_some_and(|m| !m.is_empty()) {
        save(&dir.join(format!("{id}.usage")), &usage.to_string());
    }
    sensor(&dir.join(format!("{id}.model")), &p.0["model"]["id"], true);
    sensor(
        &dir.join(format!("{id}.window")),
        &ctx["context_window_size"],
        true,
    );
    if let Ok(pane) = env::var("HERDR_PANE_ID")
        && safe(&pane)
    {
        save(&dir.join("panes").join(pane), id);
    }
}
fn stamp(path: &Path) -> Option<String> {
    let meta = path.metadata().ok()?;
    let time = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(format!(
        "# {}.{:09} {}",
        time.as_secs(),
        time.subsec_nanos(),
        meta.len()
    ))
}
fn configured(paths: &ClaudePaths) -> Option<String> {
    let default = paths.orchestration();
    let path = env::var_os("ORCH_CONFIG")
        .filter(|p| !p.is_empty())
        .map_or_else(|| default.clone(), Into::into);
    if !path.is_file() || path.metadata().ok()?.len() > 1_048_576 {
        return None;
    }
    let cache = paths.root().join("coordinator/statusline-blocks");
    let before = stamp(&path)?;
    if path == default
        && let Ok(data) = publish::optional(&cache)
    {
        let mut lines = data.lines();
        if lines.next() == Some(&before) {
            return Some(lines.collect::<Vec<_>>().join(","));
        }
    }
    let blocks = settings::usage_values()
        .ok()?
        .remove("ORCH_STATUSLINE_BLOCKS")?;
    if path == default && stamp(&path).as_ref() == Some(&before) {
        let rows = blocks.replace(',', "\n");
        let _ = publish::write(
            &cache,
            &format!(
                "{before}\n{rows}{}",
                if rows.is_empty() { "" } else { "\n" }
            ),
        );
    }
    Some(blocks)
}
pub(crate) fn blocks(paths: &ClaudePaths) -> String {
    env::var("ORCH_STATUSLINE_BLOCKS")
        .ok()
        .or_else(|| configured(paths))
        .unwrap_or_else(|| "model,context,repo,worktree,branch,style,usage".into())
}
