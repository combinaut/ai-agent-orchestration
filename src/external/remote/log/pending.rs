use super::{DeviceId, Event, Folder, Log, Transaction, mailbox};
use std::{fs::File, io};

const FILE: &str = "signed-out.json";
const LIMIT: usize = 1024;

fn lock(folder: &Folder) -> io::Result<File> {
    let file = folder.open_or_create("signed-out.lock")?;
    file.try_lock().map_err(io::Error::other)?;
    Ok(file)
}

fn devices(folder: &Folder) -> io::Result<Vec<DeviceId>> {
    let Some(bytes) = folder.read(FILE, LIMIT as u64)? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_slice(&bytes)?)
}

impl Log {
    pub(in crate::external::remote) fn sign_out(&self, id: DeviceId) -> io::Result<()> {
        self.cancel_writer(id);
        self.end_device(id, Event::SignedOut)
    }

    pub(in crate::external::remote) fn locked_out(&self, id: DeviceId) -> io::Result<()> {
        self.end_device(id, Event::LockedOut)
    }

    fn end_device(&self, id: DeviceId, event: fn(DeviceId) -> Event) -> io::Result<()> {
        if self.write(event(id)).is_ok() {
            return Ok(());
        }
        let _guard = lock(&self.folder)?;
        let mut pending = devices(&self.folder)?;
        if pending.contains(&id) {
            return Ok(());
        }
        pending.push(id);
        let bytes = serde_json::to_vec(&pending)?;
        if bytes.len() > LIMIT {
            return Err(io::Error::other("too many pending sign-outs"));
        }
        self.folder.replace(FILE, &bytes)
    }

    pub(super) fn pending(&self) -> Result<Option<Pending>, super::Error> {
        let failed = |e| super::Error::Pending(self.folder.path(FILE), e);
        if self.folder.identity(FILE).map_err(failed)?.is_none() {
            return Ok(None);
        }
        let guard = lock(&self.folder).map_err(failed)?;
        Ok(Some(Pending {
            _guard: guard,
            devices: devices(&self.folder).ok(),
        }))
    }
}

pub(super) struct Pending {
    _guard: File,
    devices: Option<Vec<DeviceId>>,
}

impl Pending {
    pub(super) fn cancel_with_audit(&self, db: &Transaction<'_>) -> rusqlite::Result<bool> {
        match self.cancel(db, true) {
            Err(e) if e.sqlite_error_code() == Some(super::ErrorCode::DiskFull) => Ok(false),
            result => result.map(|()| true),
        }
    }

    pub(super) fn cancel(&self, db: &Transaction<'_>, audit: bool) -> rusqlite::Result<()> {
        let Some(ids) = &self.devices else {
            return mailbox::cancel(db, None, audit);
        };
        for &id in ids {
            mailbox::cancel(db, Some(id), audit)?;
        }
        Ok(())
    }

    pub(super) fn clear(self, folder: &Folder) -> Result<(), super::Error> {
        let path = folder.path(FILE);
        if self.devices.is_some() {
            let _ = crate::external::publish::remove_if_exists(&path);
            return Ok(());
        }
        let bad = folder.path("signed-out.json.bad");
        std::fs::rename(&path, &bad).map_err(|e| super::Error::Pending(path, e))?;
        eprintln!(
            "orch: moved unreadable signed-out.json to {} and cancelled waiting messages",
            bad.display()
        );
        Ok(())
    }
}
