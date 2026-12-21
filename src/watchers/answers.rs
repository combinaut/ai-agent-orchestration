use super::{Error, Mode, Paths, Result, State, Store, event, watch};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
pub(super) fn scan(db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let values = crate::external::settings::values().map_err(|e| Error::Invalid(e.to_string()))?;
    let dir = match values["ORCH_USER_QUESTIONS_DIR"].as_str() {
        "" => paths.claude.root().join("coordinator/questions"),
        path => PathBuf::from(path),
    };
    let files = watch::files(&dir)?;
    let mut claims = BTreeMap::new();
    for path in files
        .iter()
        .filter(|p| {
            p.to_string_lossy().ends_with(".answer.processing")
                || p.extension().is_some_and(|s| s == "answer")
        })
        .take(200)
    {
        if let Some((key, value)) = claim(path, db.preview)? {
            claims.insert(key, value);
        }
    }
    let (state, alerts) = event::changes(old, claims, now);
    db.save(Mode::Answers, state.clone(), &alerts, now)?;
    if db.preview {
        return Ok(());
    }
    for key in state.active.keys() {
        let path = dir.join(key);
        fs::rename(&path, path.with_extension("seen"))?;
    }
    Ok(())
}
fn claim(path: &Path, preview: bool) -> Result<Option<(String, String)>> {
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| Error::Invalid("invalid answer filename".into()))?;
    let slug = name.split('.').next().unwrap_or_default();
    if !path.with_file_name(format!("{slug}.md")).is_file() || !path.symlink_metadata()?.is_file() {
        return Ok(None);
    }
    let mut key = name.to_owned();
    if !preview && name.ends_with(".answer") {
        key = format!(
            "{slug}.{}.answer.processing",
            jiff::Timestamp::now().as_nanosecond()
        );
        fs::rename(path, path.with_file_name(&key))?;
    }
    let data = watch::read(&path.with_file_name(&key), 4096)?;
    let line = if data.trim().is_empty() {
        format!("ANSWERS blank {slug}")
    } else {
        format!("ANSWER {slug}: {data}")
    };
    Ok(Some((key, line)))
}
