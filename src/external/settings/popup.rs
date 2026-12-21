use super::{Error, Paths, Result, exports, feed, settings::edit::Draft};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const MAX: u64 = 1 << 20;
const TEMPLATE: &str = include_str!("../../../config/orchestration.toml.example");

pub(crate) struct FileStore {
    pub path: PathBuf,
    pub coordinator: PathBuf,
    pub default: bool,
}

impl FileStore {
    pub(crate) fn open() -> Result<(Self, Draft)> {
        let paths = Paths::for_settings().map_err(|e| Error(e.to_string()))?;
        let default = env::var_os("ORCH_CONFIG").is_none_or(|v| v.is_empty());
        let path = if default {
            paths.claude.orchestration()
        } else {
            paths.orch.settings().into()
        };
        let store = Self {
            path,
            default,
            coordinator: paths.claude.root().join("coordinator"),
        };
        let mut draft = Draft::default();
        draft.env = exports();
        Ok((store, draft))
    }

    fn target(&self) -> Result<PathBuf> {
        match self.path.canonicalize() {
            Ok(path) if path.is_file() => Ok(path),
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    && self.default
                    && !self.path.is_symlink() =>
            {
                Ok(self.path.clone())
            }
            _ => Err(Error(format!(
                "cannot read settings file: {}",
                self.path.display()
            ))),
        }
    }
}
impl super::settings::Store for FileStore {
    fn path(&self) -> &Path {
        &self.path
    }
    fn edit(&self) -> Result<()> {
        crate::external::popup::edit(&self.path)
    }
    fn reload(&self, draft: &mut Draft) -> Result<()> {
        let text = read(&self.target()?).map_err(|e| problem(&e))?;
        draft.load(text.as_deref().unwrap_or_default())
    }

    fn save(&self, draft: &mut Draft, status_only: bool) -> Result<&'static str> {
        let changes = draft.changed(status_only);
        if status_only && changes.is_empty() {
            return Ok("nothing to save");
        }
        if changes.is_empty() && draft.pending.is_empty() {
            return Ok("nothing to apply");
        }
        let dir = self.coordinator.join("watchers/prod-context");
        if !status_only {
            feed::monitor(&dir)?;
        }
        if !changes.is_empty() {
            self.write(draft, status_only)?;
        }
        for s in changes {
            draft.revert(s);
            if !status_only && !draft.pending.contains(&s.key) {
                draft.pending.push(s.key);
            }
        }
        if status_only {
            return Ok("Saved status line");
        }
        feed::send(&dir, &draft.pending).map_err(|e| Error(format!("not sent: {e}")))?;
        draft.pending.clear();
        Ok("Sent to the Coordinator")
    }
}

impl FileStore {
    fn write(&self, draft: &mut Draft, status_only: bool) -> Result<()> {
        let path = self.target()?;
        let changes = draft.changed(status_only);
        for _ in 0..3 {
            let old = read(&path).map_err(|e| problem(&e))?;
            draft.load(old.as_deref().unwrap_or_default())?;
            let text = draft.render(old.as_deref().unwrap_or(TEMPLATE), &changes)?;
            if !replace(&path, &text, old.as_deref()).map_err(|e| problem(&e))? {
                continue;
            }
            draft.load(&text)?;
            if self.default && changes.iter().any(|s| s.key == "statusline.blocks") {
                let _ = self.cache(&path, &draft.edits["ORCH_STATUSLINE_BLOCKS"]);
            }
            return Ok(());
        }
        Err(Error("the file keeps changing; nothing written".into()))
    }

    fn cache(&self, path: &Path, blocks: &str) -> io::Result<()> {
        let stat = path.metadata()?;
        fs::create_dir_all(&self.coordinator)?;
        let mut tmp = NamedTempFile::new_in(&self.coordinator)?;
        writeln!(
            tmp,
            "# {}.{:09} {}",
            stat.mtime(),
            stat.mtime_nsec(),
            stat.len()
        )?;
        for name in blocks.split(',').filter(|s| !s.is_empty()) {
            writeln!(tmp, "{name}")?;
        }
        tmp.as_file().sync_all()?;
        tmp.persist(self.coordinator.join("statusline-blocks"))?;
        Ok(())
    }
}

fn problem(e: &io::Error) -> Error {
    Error(e.to_string())
}

fn read(path: &Path) -> io::Result<Option<String>> {
    let file = match fs::File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut text = String::new();
    file.take(MAX + 1).read_to_string(&mut text)?;
    size(&text)?;
    Ok(Some(text))
}

fn size(text: &str) -> io::Result<()> {
    if text.len() as u64 > MAX {
        return Err(io::Error::other("too large to edit (over 1048576 bytes)"));
    }
    Ok(())
}

fn replace(path: &Path, text: &str, old: Option<&str>) -> io::Result<bool> {
    size(text)?;
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("no parent directory"))?;
    fs::create_dir_all(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    tmp.write_all(text.as_bytes())?;
    if old.is_some() {
        tmp.as_file()
            .set_permissions(path.metadata()?.permissions())?;
    }
    tmp.as_file().sync_all()?;
    if old.is_none() {
        return match tmp.persist_noclobber(path) {
            Ok(_) => Ok(true),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(e.error),
        };
    }
    let current = read(path)?;
    if current.as_deref() != old {
        return Ok(false);
    }
    tmp.persist(path)?;
    Ok(true)
}

#[cfg(test)]
#[test]
fn replacement_rejects_concurrent_creation_and_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "other").unwrap();
    for expected in [None, Some("original")] {
        assert!(!replace(&path, "mine", expected).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "other");
    }
}
