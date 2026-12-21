mod follow;
mod jump;
mod queue;
mod terminal;
pub(crate) use follow::Files;
mod config;
use crate::domain::todo::{Error, Pending, Scan, Source, State};
pub(crate) use config::Config;
use std::{fs, io::Write, path::Path, time::SystemTime};

fn scan(directory: &Path) -> Scan {
    let mut sources = std::collections::BTreeMap::new();
    for entry in fs::read_dir(directory).ok()? {
        let path = entry.ok()?.path();
        if path.extension().is_none_or(|s| s != "md") {
            continue;
        }
        let name = path.file_name()?.to_string_lossy().into_owned();
        let source =
            fs::read_to_string(path).map_or(Source::Unreadable, |text| Source::parse(&name, &text));
        sources.insert(name, source);
    }
    Some(sources)
}

fn pending(directory: &Path) -> impl Iterator<Item = Pending> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|s| s == "json"))
        .filter_map(|path| serde_json::from_slice(&fs::read(path).ok()?).ok())
}

fn publish(path: &Path, content: &[u8]) -> Result<(), Error> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(content)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub(crate) fn merge(status: &Path, state: &Path, output: &Path, queue: &Path) -> Result<(), Error> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let _lock = state_lock(state)?;
    let mut saved = load(state)?;
    let markdown = saved.merge(scan(status), pending(queue), now);
    publish(state, &serde_json::to_vec(&saved)?)?;
    publish(output, markdown.as_bytes())
}

fn load(state: &Path) -> Result<State, Error> {
    match fs::read(state) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(e.into()),
    }
}

fn state_lock(state: &Path) -> Result<fs::File, Error> {
    if let Some(parent) = state.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut name = state.as_os_str().to_owned();
    name.push(".lock");
    let lock = fs::File::options().append(true).create(true).open(name)?;
    lock.lock()?;
    Ok(lock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn competing_merge_reads_the_committed_generation() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let state = root.join("state");
        let guard = state_lock(&state).unwrap();
        let rival = fs::File::open(root.join("state.lock")).unwrap();
        assert!(matches!(
            rival.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        std::thread::scope(|scope| {
            let other =
                scope.spawn(|| merge(&root.join("missing"), &state, &root.join("output"), root));
            fs::write(
                &state,
                include_bytes!("../../../tests/fixtures/todo/state.json"),
            )
            .unwrap();
            drop(guard);
            other.join().unwrap().unwrap();
        });
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(state).unwrap()).unwrap();
        assert_eq!(saved["first_seen"].as_object().unwrap().len(), 2);
    }
}

mod panel;
pub(crate) use panel::Store;
