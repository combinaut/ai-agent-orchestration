use super::{Folder, Log, PathBuf, Result, Transaction};
use crate::domain::remote::message::valid_id;
use std::{collections::HashSet, fs, io, path::Path};

impl Log {
    pub(in crate::external::remote) fn shown(&self) -> io::Result<Folder> {
        Folder::open(self.folder.path("shown"))
    }

    pub(in crate::external::remote) fn directory(&self) -> io::Result<PathBuf> {
        Folder::open(self.folder.path("uploads"))?
            .path("")
            .canonicalize()
    }

    pub(in crate::external::remote) fn start_uploads(&self) {
        if let Err(error) = self.sweep(super::clock::seconds(), true) {
            self.uploads.disabled.store(true, super::Ordering::Release);
            eprintln!("orch: uploads disabled after cleanup failed: {error}");
        }
    }

    pub(in crate::external::remote::log) fn cancel_writer(&self, device: super::DeviceId) {
        if let Ok(slots) = self.uploads.active.lock()
            && let Some(slot) = slots.iter().find(|s| s.key.device == device)
        {
            slot.cancel.send_replace(true);
        }
    }

    pub(in crate::external::remote) async fn stop_uploads(&self) {
        self.uploads.disabled.store(true, super::Ordering::Release);
        let Ok(parts) = self.uploads.active.lock().map(|slots| {
            slots
                .iter()
                .map(|slot| {
                    slot.cancel.send_replace(true);
                    slot.path.with_extension("part")
                })
                .collect::<Vec<_>>()
        }) else {
            return;
        };
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(1)
            && self
                .uploads
                .active
                .lock()
                .is_ok_and(|slots| !slots.is_empty())
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        for path in parts {
            if let Err(error) = remove(&path) {
                eprintln!("orch: could not remove unfinished upload: {error}");
            }
        }
    }

    pub(in crate::external::remote) fn sweep(
        &self,
        now: i64,
        include_orphans: bool,
    ) -> std::result::Result<(), super::super::Error> {
        self.mailbox(|db| {
            self.expired(db, now)?;
            if include_orphans {
                self.orphans(db)?;
            }
            Ok(())
        })
    }

    fn orphans(&self, db: &Transaction<'_>) -> Result<()> {
        let dir = self.directory().map_err(failure)?;
        let mut keep = HashSet::new();
        for slot in self
            .uploads
            .active
            .lock()
            .map_err(|_| rusqlite::Error::InvalidQuery)?
            .iter()
        {
            keep.insert(slot.path.clone());
            keep.insert(slot.path.with_extension("part"));
            keep.insert(super::jpeg(&slot.path));
        }
        let mut query = db.prepare("SELECT path,preview FROM uploads")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let path: String = row.get(0)?;
            if row.get::<_, bool>(1)? {
                keep.insert(PathBuf::from(format!("{path}.jpg")));
            }
            keep.insert(PathBuf::from(path));
        }
        for entry in fs::read_dir(dir).map_err(failure)? {
            let path = entry.map_err(failure)?.path();
            if generated(&path) && !keep.contains(&path) {
                remove(&path)?;
            }
        }
        Ok(())
    }

    pub(in crate::external::remote::log) fn expired(
        &self,
        db: &Transaction<'_>,
        now: i64,
    ) -> Result<()> {
        let mut query = db.prepare("SELECT path,preview FROM uploads WHERE expires<=?1")?;
        let mut rows = query
            .query_map([now], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
            })?
            .peekable();
        if rows.peek().is_none() {
            return Ok(());
        }
        let dir = self.directory().map_err(failure)?;
        for row in rows {
            let (path, preview) = row?;
            if Path::new(&path).parent() != Some(dir.as_path()) {
                continue;
            }
            remove(Path::new(&path))?;
            if preview {
                remove(Path::new(&format!("{path}.jpg")))?;
            }
        }
        db.execute("DELETE FROM uploads WHERE expires<=?1", [now])?;
        Ok(())
    }
}

fn generated(path: &Path) -> bool {
    path.file_name()
        .and_then(|v| v.to_str())
        .and_then(|v| v.split_once('.'))
        .is_some_and(|(id, ext)| {
            valid_id(id)
                && (ext == "part"
                    || ext.strip_suffix(".jpg").is_some_and(|s| {
                        crate::domain::remote::message::extension(&format!("x.{s}")) == Some(s)
                    })
                    || crate::domain::remote::message::suffix(&format!("x.{ext}")) == ext)
        })
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(failure(e)),
        _ => Ok(()),
    }
}

fn failure(e: io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}
