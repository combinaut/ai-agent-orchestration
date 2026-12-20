use super::super::{BTreeMap, Error, Layout, Path, PathBuf, fs, io, read};
use serde_json::Value;

pub(super) fn open_work(layout: &Layout) -> Result<bool, Error> {
    let saved = layout.claude().join("coordinator/open-work.json");
    match fs::metadata(&saved) {
        Ok(info) if info.is_file() => {}
        Ok(_) => return Err(invalid(&saved, "expected a regular file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(Error::Read(saved, error)),
    }
    let data = read(&saved)?;
    let mut snapshot: BTreeMap<String, Value> =
        serde_json::from_str(&data).map_err(|error| invalid(&saved, error))?;
    let clones: Vec<PathBuf> =
        serde_json::from_value(snapshot.remove("clones").unwrap_or_default())
            .map_err(|error| invalid(&saved, format!("clones: {error}")))?;
    for repo in clones {
        if legacy_scan(&repo)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn invalid(path: &Path, error: impl std::fmt::Display) -> Error {
    Error::Read(
        path.into(),
        io::Error::new(io::ErrorKind::InvalidData, error.to_string()),
    )
}

fn scan_setting(path: &Path) -> Result<Option<bool>, Error> {
    if !path.is_file() {
        return Ok(None);
    }
    let table = read(path)?
        .parse::<toml::Table>()
        .map_err(|e| Error::Refused(format!("{}: {}", path.display(), e.message())))?;
    Ok(table
        .get("legacy")
        .and_then(|v| v.get("scan"))
        .and_then(toml::Value::as_bool))
}

fn legacy_scan(repo: &Path) -> Result<bool, Error> {
    let shared = scan_setting(&repo.join(".orchestration.toml"))?;
    let local = scan_setting(&repo.join(".orchestration.local.toml"))?;
    Ok(local.or(shared).unwrap_or_default())
}

#[cfg(test)]
mod tests;
