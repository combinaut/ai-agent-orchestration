use super::{Alert, Error, Mode, Paths, Result, State, Store, event, watch};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub(super) fn scan(db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let values = crate::external::settings::values().map_err(|e| Error::Invalid(e.to_string()))?;
    let dir = match values["ORCH_USER_QUESTIONS_DIR"].as_str() {
        "" => paths.claude.root().join("coordinator/questions"),
        path => PathBuf::from(path),
    };
    let claims = collect(&dir, db.preview)?;
    let (state, alerts) = step(old, claims, now);
    db.save(Mode::Answers, state.clone(), &alerts, now)?;
    if db.preview {
        return Ok(());
    }
    for (key, text) in state
        .active
        .iter()
        .filter(|(k, _)| !k.starts_with("failure:"))
    {
        let path = dir.join(key);
        if text.starts_with("ANSWERS blank ") {
            fs::remove_file(path)?;
        } else {
            fs::rename(&path, path.with_extension("seen"))?;
        }
    }
    Ok(())
}
type Claims = BTreeMap<String, String>;
fn step(old: &State, claims: Claims, now: i64) -> (State, Vec<Alert>) {
    let (state, mut alerts) = event::changes(old, claims, now);
    for key in old.active.keys().filter(|k| !state.active.contains_key(*k)) {
        if let Some(path) = key.strip_prefix("failure:") {
            alerts.push(Alert::clear(&format!("ANSWERS READ RECOVERED {path}")));
        }
    }
    (state, alerts)
}
fn collect(dir: &Path, preview: bool) -> Result<Claims> {
    let mut files = watch::files(dir)?;
    files.sort_by_key(|p| !p.to_string_lossy().ends_with(".answer.processing"));
    let mut claims = Claims::new();
    let mut blocked = BTreeSet::new();
    for path in files.iter().filter(|p| {
        p.to_string_lossy().ends_with(".answer.processing")
            || p.extension().is_some_and(|s| s == "answer")
    }) {
        if claims.len() >= 200 {
            break;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let slug = name.split('.').next().unwrap_or_default().to_owned();
        if blocked.contains(&slug) {
            continue;
        }
        match claim(path, preview) {
            Ok(Some((key, value))) => {
                claims.insert(key, value);
            }
            Ok(None) => {}
            Err(err) => {
                eprintln!("{}: {err}", path.display());
                blocked.insert(slug);
                let name = path.display();
                claims.insert(
                    format!("failure:{name}"),
                    format!("ANSWERS READFAIL {name}"),
                );
            }
        }
    }
    Ok(claims)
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
