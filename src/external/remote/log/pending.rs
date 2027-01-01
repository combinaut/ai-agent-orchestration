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
        if self.write(Event::SignedOut(id)).is_ok() {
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

    pub(super) fn cancel_signed_out(&self, db: &Transaction<'_>) -> rusqlite::Result<Option<File>> {
        let failed = |e| rusqlite::Error::ToSqlConversionFailure(Box::new(e));
        if self.folder.identity(FILE).map_err(failed)?.is_none() {
            return Ok(None);
        }
        let guard = lock(&self.folder).map_err(failed)?;
        for id in devices(&self.folder).map_err(failed)? {
            mailbox::cancel(db, Some(id))?;
        }
        Ok(Some(guard))
    }

    pub(super) fn clear_signed_out(&self, _guard: File) {
        let _ = crate::external::publish::remove_if_exists(&self.folder.path(FILE));
    }
}
