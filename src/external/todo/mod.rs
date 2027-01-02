mod follow;
mod jump;
mod labels;
pub(crate) mod live;
pub(crate) mod turn;
pub(crate) use labels::Labels;
mod queue;
pub(crate) mod review;
mod terminal;
pub(crate) use follow::Files;
mod config;
use crate::domain::todo::{Error, Pending, Scan, Source, State};
pub(crate) use config::Config;
use std::{fs, path::Path, time::SystemTime};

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
    write_file(path, content)
        .map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", path.display())).into())
}

#[cfg(test)]
#[test]
fn denied_answer() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let queue = tmp.path().join("todo-answers");
    fs::create_dir(&queue).unwrap();
    fs::set_permissions(&queue, fs::Permissions::from_mode(0o555)).unwrap();
    let path = queue.join("answer.json");
    let result = publish(&path, b"{}");
    fs::set_permissions(&queue, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains(&path.display().to_string())
    );
}

fn write_file(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    super::publish::replace_synced(parent, path, content)
}

pub(crate) fn merge(
    status: &Path,
    state: &Path,
    output: &Path,
    queue: &Path,
    herdr: &str,
) -> Result<(), Error> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let mut sources = scan(status);
    let agents = live::agents(herdr);
    if let Some(sources) = &mut sources {
        live::add(agents.as_deref().unwrap_or_default(), sources);
    }
    let labels = Labels::from_agents(agents.as_deref());
    let _lock = state_lock(state)?;
    let mut saved = load(state)?;
    saved.presence.observe(
        sources
            .iter()
            .flat_map(std::collections::BTreeMap::keys)
            .map(String::as_str),
        labels.0.as_ref(),
        now.as_secs(),
    );
    let markdown = saved.merge(sources, pending(queue), now.as_secs_f64());
    publish(state, &serde_json::to_vec(&saved)?)?;
    publish(output, labels.markdown(&markdown).as_bytes())
}

impl Files {
    pub(crate) fn merge(&self, herdr: &str) -> Result<(), Error> {
        merge(&self.status, &self.state, &self.output, &self.queue, herdr)
    }
}

pub(crate) fn decode_state(path: &Path, bytes: &[u8]) -> State {
    serde_json::from_slice(bytes).unwrap_or_else(|error| {
        eprintln!(
            "warning: invalid to-do state at {}: {error}. Ignoring invalid data.",
            path.display()
        );
        State::recover(bytes)
    })
}

fn load(state: &Path) -> Result<State, Error> {
    match fs::read(state) {
        Ok(bytes) => Ok(decode_state(state, &bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn state_lock(state: &Path) -> Result<fs::File, Error> {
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
            let other = scope.spawn(|| {
                merge(
                    &root.join("missing"),
                    &state,
                    &root.join("output"),
                    root,
                    "herdr",
                )
            });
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
#[cfg(feature = "remote")]
pub(crate) mod read;
#[cfg(feature = "remote")]
pub(crate) mod submit;
pub(crate) use panel::Store;
