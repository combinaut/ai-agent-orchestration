use super::error;
use crate::{
    domain::reviews::{
        Sha,
        gate::{Identity, Pr, identity},
        github::Result,
    },
    external::agents,
};
use serde_json::{Value, json};
use std::{
    env,
    fs::{DirBuilder, File},
    io::{ErrorKind, Read},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
pub(crate) fn worker() -> Result<Identity> {
    worker_for(Duration::from_secs(5))
}
pub(crate) fn worker_for(timeout: Duration) -> Result<Identity> {
    let pane = env::var("HERDR_PANE_ID")
        .ok()
        .filter(|p| !p.is_empty())
        .ok_or_else(|| error("HERDR_PANE_ID is missing"))?;
    let client = agents::Client::with_bin("herdr".into(), None);
    let agent = client
        .query_for(&["agent", "get", &pane], timeout)
        .map_err(|e| error(format!("cannot identify the Herdr session: {e}")))?;
    Identity::worker(&pane, &agent["agent"])
}
pub(crate) fn dir(pr: &Pr, head: &str) -> Result<PathBuf> {
    let home = env::home_dir().ok_or_else(|| error("missing HOME"))?;
    dir_in(&home, pr, head)
}
pub(crate) fn dir_in(home: &Path, pr: &Pr, head: &str) -> Result<PathBuf> {
    Sha::parse("head", head)
        .map_err(|_| error(format!("expected a full commit SHA, got '{head}'")))?;
    Ok(home
        .join(".claude/coordinator/gates")
        .join(&pr.repo)
        .join(pr.number.to_string())
        .join(head))
}
fn load(path: &Path) -> Result<Option<Value>> {
    let f = match File::open(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut bytes = Vec::new();
    f.take(2_097_153).read_to_end(&mut bytes)?;
    if bytes.len() > 2_097_152 {
        return Err(error("oversized gate record"));
    }
    Ok(Some(serde_json::from_slice(&bytes).unwrap_or_default()))
}
pub(crate) fn read(path: &Path) -> Result<Value> {
    Ok(load(path)?.unwrap_or_default())
}
pub(crate) fn authors(path: &Path, head: &str) -> Result<Vec<Identity>> {
    let Some(data) = load(path)? else {
        return Ok(vec![]);
    };
    if data["authors"].is_null()
        && let Some(id) = identity(&data, head)
    {
        return Ok(vec![id]);
    }
    if data["head"] == head
        && let Ok(ids) = serde_json::from_value::<Vec<Identity>>(data["authors"].clone())
        && !ids.is_empty()
        && ids.iter().all(Identity::valid)
    {
        return Ok(ids);
    }
    Err(error(format!(
        "invalid author record at {}",
        path.display()
    )))
}
pub(crate) fn create(dir: &Path) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    Ok(())
}
pub(crate) fn lock(path: &Path) -> Result<File> {
    let lock = File::options().create(true).append(true).open(path)?;
    agents::lock::until(
        &lock,
        Instant::now() + Duration::from_secs(10),
        Duration::from_millis(20),
        || false,
    )?;
    Ok(lock)
}
pub(crate) fn save(path: &Path, value: &Value) -> Result<()> {
    let tmp = NamedTempFile::new_in(path.parent().ok_or_else(|| error("missing parent"))?)?;
    serde_json::to_writer(tmp.as_file(), value)?;
    tmp.persist(path).map_err(|e| error(e.error))?;
    Ok(())
}
pub(crate) fn author(dir: &Path, head: &str, id: Identity) -> Result<PathBuf> {
    create(dir)?;
    let path = dir.join("author.json");
    let _lock = lock(&dir.join("author.lock"))?;
    let mut list = authors(&path, head)?;
    if !list.contains(&id) {
        list.push(id);
        let data = json!({"authors":list,"head":head});
        if data.to_string().len() > 2_097_152 {
            return Err(error("oversized gate record"));
        }
        save(&path, &data)?;
    }
    Ok(path)
}
pub(crate) fn immutable(path: &Path, head: &str, id: &Identity, event: Option<&str>) -> Result<()> {
    let dir = path.parent().ok_or_else(|| error("missing parent"))?;
    create(dir)?;
    let mut data = serde_json::to_value(id)?;
    data["head"] = json!(head);
    if let Some(s) = event {
        data["event"] = json!(s);
    }
    let tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer(tmp.as_file(), &data)?;
    match tmp.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() != ErrorKind::AlreadyExists => Err(e.error.into()),
        Err(_) if read(path)? == data => Ok(()),
        Err(_) => Err(error(format!(
            "{} already records another session",
            path.display()
        ))),
    }
}
#[test]
fn concurrent_authors() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    let write = |i: usize| {
        author(
            path,
            "head",
            Identity {
                kind: "codex".into(),
                session: (i % 4).to_string(),
            },
        )
        .unwrap()
    };
    std::thread::scope(|scope| {
        for i in 0..8 {
            scope.spawn(move || write(i));
        }
    });
    assert_eq!(authors(&path.join("author.json"), "head").unwrap().len(), 4);
}
