use super::super::{BTreeMap, Error, Layout, Path, PathBuf, fs, read};
use serde_json::Value;

pub(super) fn open_work(layout: &Layout) -> Result<bool, Error> {
    Ok(first_repo(layout)?.is_some())
}

pub(in crate::external::setup) fn first_repo(layout: &Layout) -> Result<Option<PathBuf>, Error> {
    for repo in clones(layout)? {
        if legacy_scan(&repo)? {
            return Ok(Some(repo));
        }
    }
    Ok(None)
}
pub(in crate::external::setup) fn clones(layout: &Layout) -> Result<Vec<PathBuf>, Error> {
    let saved = super::super::relocate::input(
        &layout.claude().join("coordinator/open-work.json"),
        &layout.orch.join("state/open-work/open-work.json"),
        &layout.orch,
    )?;
    Ok(saved_clones(&saved).unwrap_or_default())
}

fn saved_clones(path: &Path) -> Option<Vec<PathBuf>> {
    if !path.is_file() {
        return None;
    }
    let data = fs::read(path).ok()?;
    let mut snapshot: BTreeMap<String, Value> = serde_json::from_slice(&data).ok()?;
    snapshot.get("repos")?.as_array()?;
    serde_json::from_value(snapshot.remove("clones")?).ok()
}

fn scan_setting(path: &Path) -> Result<Option<bool>, Error> {
    if !path.is_file() {
        return Ok(None);
    }
    let original = read(path)?;
    let personal = path.ends_with(".orchestration.local.toml");
    let update = if personal {
        crate::domain::setup::config::convert(path, &original)?
    } else {
        None
    };
    let text = update
        .as_ref()
        .map_or(original.as_str(), |c| c.updated.as_str());
    let values =
        crate::domain::settings::repo(&path.to_string_lossy(), text, personal).map_err(|e| {
            Error::Refused(format!(
                "cannot read the repo settings of the open-work clones. {e}"
            ))
        })?;
    Ok(values.get("ORCH_LEGACY_SCAN").map(|s| s == "1"))
}

fn legacy_scan(repo: &Path) -> Result<bool, Error> {
    let shared = scan_setting(&repo.join(".orchestration.toml"))?;
    let local = scan_setting(&repo.join(".orchestration.local.toml"))?;
    Ok(local.or(shared).unwrap_or_default())
}

#[cfg(test)]
mod tests;
