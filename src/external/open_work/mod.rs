mod git;
use crate::domain::open_work::{Discovery, Error, Found, Result};
pub(crate) use git::Local;
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

fn saved(path: &Path) -> Option<Found> {
    let mut data = Vec::new();
    let limit = 16 * 1024 * 1024;
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() as u64 > limit {
        return None;
    }
    serde_json::from_slice(&data).ok()
}
fn save(path: &Path, found: &Found) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(file.as_file(), found)?;
    file.persist(path)?;
    Ok(())
}
pub(crate) fn snapshot(result: Result<Discovery>, path: &Path) -> Result<Found> {
    let file = path.display();
    let Discovery { mut found, failed } = match result {
        Ok(live) => live,
        Err(e) => {
            let prior = saved(path).ok_or_else(|| {
                Error::Unavailable(format!(
                    "open work unreadable ({e}) and no saved set at {file}"
                ))
            })?;
            eprintln!("open work unreadable ({e}); using the repos last discovered in {file}");
            return Ok(prior);
        }
    };
    if !failed.is_empty() {
        eprintln!(
            "{}; adding the repos last discovered in {file}",
            failed.join("; ")
        );
        if let Some(previous) = saved(path) {
            found.merge(previous);
        }
    } else if let Err(e) = save(path, &found) {
        eprintln!("cannot save the discovered repos to {file}: {e}");
    }
    Ok(found)
}
use crate::domain::open_work::owners::Owners;
pub(crate) fn statuses(dir: &Path, architects: &Owners) -> Result<Owners> {
    let mut owners = Owners::default();
    let files = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(owners),
        Err(e) => {
            return Err(Error::Unavailable(format!(
                "status directory unreadable: {e}"
            )));
        }
        Ok(rows) => rows,
    };
    for entry in files {
        let path = entry?.path();
        let Some(name) = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix(".md"))
        else {
            continue;
        };
        let id = crate::external::status_file::workspace(name)
            .filter(|id| architects.names.values().any(|known| known == id))
            .or_else(|| architects.names.get(name).map(String::as_str));
        let Some(id) = id else {
            continue;
        };
        if let Some(text) = status(&path) {
            owners.status(id, &text);
        }
    }
    Ok(owners)
}
fn status(path: &Path) -> Option<String> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let size = file.take(262_145).read_to_string(&mut text).ok()?;
    (size <= 262_144).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn union_does_not_replace_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("open-work.json");
        let bytes = include_bytes!("../../../tests/fixtures/open_work/open-work.json");
        fs::write(&path, bytes).unwrap();
        let found = Found {
            clones: vec!["/new".into()],
            repos: vec!["Acme/web".into(), "fork/web".into()],
        };
        let union = snapshot(
            Ok(Discovery {
                found,
                failed: vec!["upstream".into()],
            }),
            &path,
        )
        .unwrap();
        assert_eq!(union.repos, ["acme/tools", "Acme/web", "fork/web"]);
        assert_eq!(union.clones, ["/new"]);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
