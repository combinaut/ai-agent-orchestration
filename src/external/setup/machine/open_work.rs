use super::super::{BTreeMap, Error, Layout, Path, PathBuf, fs, read};
use serde_json::Value;

#[cfg(test)]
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

use super::super::{Settings, child};

pub(super) fn selected_repo(
    layout: &Layout,
    settings: &Settings,
) -> Result<Option<PathBuf>, Error> {
    if !settings.services_enabled() || settings.families.legacy {
        return Ok(None);
    }
    if !settings.herdr {
        return first_repo(layout);
    }
    for path in live(layout, settings)? {
        if legacy_scan(&path)? {
            return Ok(Some(path));
        }
    }
    first_repo(layout)
}

fn live(layout: &Layout, settings: &Settings) -> Result<Vec<PathBuf>, Error> {
    let home = layout.home.to_string_lossy();
    let expand = |key: &str| {
        settings
            .placeholders
            .get(key)
            .map(|s| s.replace("${HOME}", &home).replace("$HOME", &home))
    };
    let Some(bin) = expand("ORCH_HERDR_BIN") else {
        return Ok(vec![]);
    };
    let Some(socket) = expand("ORCH_HERDR_SOCKET") else {
        return Ok(vec![]);
    };
    if !Path::new(&bin).is_file() {
        return Ok(vec![]);
    }
    let result = child::run(bin, |cmd| {
        cmd.env("HERDR_SOCKET_PATH", socket)
            .env("HERDR_ENV", "1")
            .args(["workspace", "list"])
    })?;
    if !result.status.success() {
        return Ok(vec![]);
    }
    Ok(roots(&result.stdout))
}
fn roots(bytes: &[u8]) -> Vec<PathBuf> {
    let data: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let rows = data.pointer("/result/workspaces").and_then(Value::as_array);
    rows.into_iter()
        .flatten()
        .filter_map(|row| row.pointer("/worktree/repo_root")?.as_str())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect()
}
