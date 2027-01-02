use super::{Active, Arc, BUSY, Code, FULL, Key, LARGE, Log, PathBuf, Transaction, clock, params};
use crate::domain::remote::message::{MIB, allowance, suffix};
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

pub(in crate::external::remote) struct Transfer {
    log: Arc<Log>,
    key: Key,
    name: String,
    pub size: u64,
    pub path: PathBuf,
    pub preview: bool,
    pub thumb: Option<Vec<u8>>,
    cancel: tokio::sync::watch::Receiver<bool>,
    saved: bool,
}

pub(super) fn begin(
    log: &Arc<Log>,
    db: &Transaction<'_>,
    slots: &mut Vec<Active>,
    key: Key,
    name: String,
    size: u64,
) -> std::result::Result<Transfer, Code> {
    let folder = log.directory().map_err(|_| FULL)?;
    let ext = suffix(&name);
    let preview = budget(
        db,
        slots,
        &key,
        size,
        cfg!(target_os = "macos") && crate::domain::remote::message::previewable(&ext),
        available(&folder)?,
    )?;
    let random = crate::external::remote::random().map_err(|_| BUSY)?;
    let id = uuid::Builder::from_random_bytes(random).into_uuid();
    let path = folder.join(format!("{id}.{ext}"));
    let (signal, cancel) = tokio::sync::watch::channel(false);
    slots.push(Active {
        key: key.clone(),
        size,
        preview,
        cancel: signal,
        path: path.clone(),
    });
    Ok(Transfer {
        log: log.clone(),
        key,
        name,
        size,
        path,
        preview,
        cancel,
        saved: false,
        thumb: None,
    })
}

fn budget(
    db: &Transaction<'_>,
    slots: &[Active],
    key: &Key,
    size: u64,
    preview: bool,
    free: u64,
) -> std::result::Result<bool, Code> {
    let sql = "SELECT count(*),coalesce(sum(size),0) FROM uploads WHERE device=?1 AND draft=?2";
    let (count, bytes): (u64, u64) = db
        .query_row(sql, (key.device.uuid().to_string(), &key.draft), |r| {
            Ok((
                r.get::<_, i64>(0)?.cast_unsigned(),
                r.get::<_, i64>(1)?.cast_unsigned(),
            ))
        })
        .map_err(|_| BUSY)?;
    if count >= 4 || bytes + size > 1024 * MIB {
        return Err(LARGE);
    }
    let sql = "SELECT count(*)+coalesce(sum(preview),0),coalesce(sum(size+preview*2097152),0) FROM uploads";
    let (mut files, used): (u64, u64) = db
        .query_row(sql, [], |r| {
            Ok((
                r.get::<_, i64>(0)?.cast_unsigned(),
                r.get::<_, i64>(1)?.cast_unsigned(),
            ))
        })
        .map_err(|_| BUSY)?;
    let mut reserved = size;
    for slot in slots {
        files += 1 + u64::from(slot.preview);
        reserved += slot.size + u64::from(slot.preview) * 2 * MIB;
    }
    allowance(files, used, reserved, free, preview).ok_or(FULL)
}

fn available(path: &Path) -> std::result::Result<u64, Code> {
    let stat = rustix::fs::statvfs(path).map_err(|_| FULL)?;
    Ok(stat.f_bavail.saturating_mul(stat.f_frsize))
}

impl Transfer {
    pub(in crate::external::remote) fn part(&self) -> PathBuf {
        self.path.with_extension("part")
    }
    pub(in crate::external::remote) fn jpeg(&self) -> PathBuf {
        super::jpeg(&self.path)
    }
    pub(in crate::external::remote) fn create(&self) -> std::result::Result<File, Code> {
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(self.part())
            .map_err(|_| FULL)
    }
    pub(in crate::external::remote) fn check_space(
        &self,
        written: u64,
    ) -> std::result::Result<(), Code> {
        let free = available(&self.part())?;
        if free < 2048 * MIB + self.size - written {
            return Err(FULL);
        }
        Ok(())
    }
    pub(in crate::external::remote) fn cancelled(&self) -> bool {
        *self.cancel.borrow()
    }
    pub(in crate::external::remote) fn close(&self) -> std::result::Result<(), Code> {
        fs::rename(self.part(), &self.path).map_err(|_| FULL)
    }
    fn check_device(&self) -> std::result::Result<(), Code> {
        let devices =
            crate::external::remote::devices::DeviceFile::of_any_host(self.log.folder.clone());
        let paired = devices.load().map_err(|_| BUSY)?;
        paired
            .iter()
            .any(|d| d.id == self.key.device)
            .then_some(())
            .ok_or(Code::UNAUTHORIZED)
    }
    pub(in crate::external::remote) fn publish(mut self) -> std::result::Result<u64, Code> {
        self.log
            .mailbox(|db| {
                if self.cancelled() {
                    return Ok(Err(Code::CONFLICT));
                }
                if let Err(status) = self.check_device() {
                    return Ok(Err(status));
                }
                let sql =
                    "INSERT INTO uploads(device,draft,item,name,size,path,preview,ready,expires)
                VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8+3600)";
                db.execute(
                    sql,
                    params![
                        self.key.device.uuid().to_string(),
                        self.key.draft,
                        self.key.item,
                        self.name,
                        self.size.cast_signed(),
                        self.path.to_string_lossy(),
                        self.preview,
                        clock::seconds()
                    ],
                )?;
                if let Some(bytes) = self.thumb.as_deref() {
                    super::super::cards::save(db, &self.key, bytes)?;
                }
                Ok(Ok(()))
            })
            .map_err(|_| BUSY)??;
        self.saved = true;
        Ok(self.size)
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if !self.saved {
            for path in [self.part(), self.path.clone(), self.jpeg()] {
                let _ = fs::remove_file(path);
            }
        }
        if let Ok(mut slots) = self.log.uploads.active.lock() {
            slots.retain(|a| a.key != self.key);
        }
    }
}
