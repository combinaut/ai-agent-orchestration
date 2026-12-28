use super::{Error, Paths, Result, exports, feed, settings::edit::Draft};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

mod apply;

const MAX: u64 = 1 << 20;
const TEMPLATE: &str = include_str!("../../../config/orchestration.toml.example");

pub(crate) struct FileStore {
    pub claude_settings: PathBuf,
    pub path: PathBuf,
    pub coordinator: PathBuf,
    pub default: bool,
}

impl FileStore {
    pub(crate) fn open() -> Result<(Self, Draft)> {
        let paths = Paths::for_settings().map_err(|e| Error(e.to_string()))?;
        let default = env::var_os("ORCH_CONFIG").is_none_or(|v| v.is_empty());
        let path = paths.config();
        let store = Self {
            claude_settings: paths.claude.settings(),
            path,
            default,
            coordinator: paths.orch.root().join("state"),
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
impl FileStore {
    fn write(&self, draft: &mut Draft, changes: &[&super::settings::Setting]) -> Result<()> {
        let path = self.target()?;
        let _guard = lock_target(&path).map_err(|e| problem(&e))?;
        for _ in 0..3 {
            let old = read(&path).map_err(|e| problem(&e))?;
            let text = draft_text(draft, changes, old.as_deref())?;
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
        let usage = self.coordinator.join("usage");
        fs::create_dir_all(&usage)?;
        let mut tmp = NamedTempFile::new_in(&usage)?;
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
        tmp.persist(usage.join("statusline-blocks"))?;
        Ok(())
    }
}

fn draft_text(
    draft: &mut Draft,
    changes: &[&super::settings::Setting],
    old: Option<&str>,
) -> Result<String> {
    draft.load(old.unwrap_or_default())?;
    draft.render(old.unwrap_or(TEMPLATE), changes)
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
        return Err(io::Error::other(format!(
            "too large to edit (over {MAX} bytes)"
        )));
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

fn lock_target(path: &Path) -> io::Result<fs::File> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("missing settings filename"))?;
    let mut lock = std::ffi::OsString::from(".");
    lock.push(name);
    lock.push(".lock");
    crate::external::agents::lock::shared(&dir.join(lock))
}

#[cfg(test)]
mod tests;
