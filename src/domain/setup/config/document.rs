use super::{Error, legacy::assignment};
use crate::domain::settings::{edit::Draft, settings};
use std::path::Path;
use toml_edit::DocumentMut;

fn migrate(draft: &mut Draft, home: &Path, text: &str) -> Result<(), Error> {
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let Some((key, raw)) = line.trim_start_matches("export ").split_once('=') else {
            return Err(Error::Refused("invalid legacy assignment".into()));
        };
        let key = renamed(key);
        if let Some(s) = settings().find(|s| s.global() && s.env == key) {
            draft.stage(s, &assignment(raw, home)?)?;
        }
    }
    Ok(())
}

pub(crate) fn prepare(home: &Path, text: &str, old: Option<&str>) -> Result<String, Error> {
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|e| Error::Refused(e.to_string()))?;
    remove_retired(&mut doc);
    let mut draft = Draft::default();
    let text = doc.to_string();
    draft.load(&text)?;
    if doc
        .get("statusline")
        .and_then(|t| t.get("blocks"))
        .is_none()
    {
        draft.edits.insert(
            "ORCH_STATUSLINE_BLOCKS",
            crate::domain::settings::BLOCKS.join(","),
        );
    }
    if let Some(old) = old {
        migrate(&mut draft, home, old)?;
    }
    Ok(draft.render(&text, &draft.changed(false))?)
}

pub(crate) fn renamed(key: &str) -> &str {
    match key {
        "ORCH_V2_LAUNCHD" => "ORCH_WATCHERS_SERVICE",
        "ORCH_V2_PR_SCOPE" => "ORCH_WATCHERS_PR_SCOPE",
        "ORCH_V2_WORKER_MODEL" => "ORCH_WATCHERS_WORKER_MODEL",
        "ORCH_V2_PRIMARY_REPO" => "ORCH_WATCHERS_PRIMARY_REPO",
        _ => key,
    }
}

fn remove_retired(doc: &mut DocumentMut) {
    for (section, key) in [
        ("pr", "repos"),
        ("focus", "skip_architects"),
        ("audit", "git_watch_repos"),
        ("pr_tabs", "topics"),
        ("install", "radar_path"),
    ] {
        if matches!(section, "pr" | "focus" | "audit")
            && doc
                .get(section)
                .is_some_and(toml_edit::Item::is_inline_table)
        {
            continue;
        }
        if let Some(t) = doc
            .get_mut(section)
            .and_then(toml_edit::Item::as_table_like_mut)
        {
            t.remove(key);
        }
    }
}
