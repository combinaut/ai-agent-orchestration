use super::{Alert, Error, Mode, Paths, Result, State, Store, event, watch};
use crate::external::questions;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub(super) fn scan(db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let values = crate::external::settings::values().map_err(|e| Error::Invalid(e.to_string()))?;
    let dir = questions::directory(&values, paths);
    let guard = if db.preview || !dir.is_dir() {
        None
    } else {
        Some(watch::lock(&dir, ".answers")?)
    };
    let claims = collect(&dir, db.preview)?;
    let (state, alerts) = step(old, claims, now);
    db.save(Mode::Answers, state.clone(), &alerts, now)?;
    if db.preview {
        return Ok(());
    }
    acknowledge(&dir, &state)?;
    if guard.is_some() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        questions::reopen(
            watch::files(&dir.canonicalize()?)?,
            now,
            &values,
            paths.claude.home(),
        );
    }
    Ok(())
}
fn acknowledge(dir: &Path, state: &State) -> Result<()> {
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
type Claims = indexmap::IndexMap<String, String>;
fn step(old: &State, claims: Claims, now: i64) -> (State, Vec<Alert>) {
    let mut alerts = claims
        .iter()
        .filter(|(key, _)| !old.active.contains_key(*key))
        .map(|(_, line)| Alert::start(line))
        .collect::<Vec<_>>();
    let (state, _) = event::changes(old, BTreeMap::from_iter(claims), now);
    for key in old.active.keys().filter(|k| !state.active.contains_key(*k)) {
        if let Some(path) = key.strip_prefix("failure:") {
            alerts.push(Alert::clear(&format!("ANSWERS READ RECOVERED {path}")));
        }
    }
    (state, alerts)
}
fn collect(dir: &Path, preview: bool) -> Result<Claims> {
    let mut files = watch::files(dir)?;
    files.sort_by_cached_key(|p| order(p));
    let mut last = latest(&files);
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
        match claim(path, preview, &mut last) {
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
fn claim(path: &Path, preview: bool, last: &mut u128) -> Result<Option<(String, String)>> {
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| Error::Invalid("invalid answer filename".into()))?;
    let slug = name.split('.').next().unwrap_or_default();
    if !path.symlink_metadata()?.is_file() {
        return Ok(None);
    }
    if !path.with_file_name(format!("{slug}.md")).try_exists()? {
        if !preview {
            fs::remove_file(path)?;
        }
        return Ok(None);
    }
    let mut key = name.to_owned();
    if !preview && name.ends_with(".answer") {
        *last = last
            .saturating_add(1)
            .max(jiff::Timestamp::now().as_nanosecond().unsigned_abs());
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|e| Error::Invalid(e.to_string()))?;
        let nonce = u128::from_be_bytes(bytes);
        key = format!("{slug}.{last:020}-{nonce:032x}.answer.processing");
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

fn order(path: &Path) -> (bool, u128) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let stamp = name
        .split('.')
        .nth(1)
        .and_then(|s| s.split_once('-'))
        .filter(|(t, id)| {
            t.len() == 20 && id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .and_then(|(t, _)| t.parse().ok());
    let modified = || {
        path.metadata()
            .ok()?
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|t| t.as_nanos())
    };
    (
        !name.ends_with(".answer.processing"),
        stamp.or_else(modified).unwrap_or_default(),
    )
}
fn latest(files: &[PathBuf]) -> u128 {
    files
        .iter()
        .filter(|p| p.extension().is_some_and(|v| v == "processing"))
        .map(|p| order(p).1)
        .max()
        .unwrap_or_default()
}
