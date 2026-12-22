use super::{Error, Layout, Path, PathBuf, complete, conflict, fs, journal, list};

type Entry = (PathBuf, Option<PathBuf>, Option<PathBuf>, Option<String>);

pub(in crate::external::setup) struct Log {
    dir: PathBuf,
    next: Option<usize>,
}

impl Log {
    pub(in crate::external::setup) fn open(layout: &Layout) -> Result<Self, Error> {
        let dir = layout.orch.join("setup/journal/managed");
        if dir.is_symlink() {
            return Err(conflict(&dir));
        }
        let next = if complete(&layout.orch)?
            && !layout.orch.join("setup/journal/recording").try_exists()?
        {
            None
        } else {
            Some(list(&dir)?.len())
        };
        Ok(Self { dir, next })
    }

    pub(in crate::external::setup) fn append(
        &mut self,
        path: &Path,
        backup: Option<&Path>,
        link: Option<&Path>,
        contents: Option<&[u8]>,
    ) -> Result<(), Error> {
        let Some(next) = &mut self.next else {
            return Ok(());
        };
        let body = contents
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| conflict(path))?;
        let bytes = serde_json::to_vec(&(path, backup, link, body)).map_err(|_| conflict(path))?;
        journal::save(&self.dir.join(format!("{next:08}")), &bytes)?;
        *next += 1;
        Ok(())
    }
}

pub(super) fn restore(layout: &Layout) -> Result<(), Error> {
    let dir = layout.orch.join("setup/journal/managed");
    if dir.is_symlink() {
        return Err(conflict(&dir));
    }
    for file in list(&dir)?.into_iter().rev() {
        if file.is_symlink() {
            return Err(conflict(&file));
        }
        if file
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with(".tmp"))
        {
            continue;
        }
        let entry: Entry =
            serde_json::from_slice(&fs::read(&file)?).map_err(|_| conflict(&file))?;
        restore_entry(layout, entry)?;
        fs::remove_file(file)?;
    }
    Ok(())
}

fn restore_entry(layout: &Layout, (path, backup, link, body): Entry) -> Result<(), Error> {
    if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
        || !path.is_absolute()
    {
        return Err(conflict(&path));
    }
    if let Some(target) = link {
        return undo_link(&path, &target);
    }
    let Some(saved) = backup else {
        return remove_generated(&path, body.as_deref());
    };
    if !saved.starts_with(layout.orch.join("setup/backups")) && !saved.starts_with(layout.claude())
    {
        return Err(conflict(&saved));
    }
    if !saved.is_symlink() && !saved.try_exists()? {
        return if path.is_symlink() || path.try_exists()? {
            Ok(())
        } else {
            Err(conflict(&saved))
        };
    }
    restore_backup(&path, &saved, body.as_deref())
}

fn undo_link(path: &Path, target: &Path) -> Result<(), Error> {
    if path.is_symlink() {
        if fs::read_link(path)? != target {
            return Err(conflict(path));
        }
        fs::remove_file(path)?;
    } else if path.try_exists()? {
        return Err(conflict(path));
    }
    Ok(())
}

fn remove_generated(path: &Path, body: Option<&str>) -> Result<(), Error> {
    if path.is_symlink() {
        return Err(conflict(path));
    }
    if !path.try_exists()? {
        return Ok(());
    }
    if body != Some(&fs::read_to_string(path)?) {
        return Err(conflict(path));
    }
    fs::remove_file(path)?;
    Ok(())
}

fn restore_backup(path: &Path, saved: &Path, body: Option<&str>) -> Result<(), Error> {
    if path.is_symlink() {
        return Err(conflict(path));
    }
    if path.is_dir() {
        fs::remove_dir(path)?;
    } else if path.try_exists()?
        && body != Some(&fs::read_to_string(path)?)
        && fs::read(path)? != fs::read(saved)?
    {
        return Err(conflict(path));
    }
    fs::rename(saved, path)?;
    Ok(())
}
