use super::{
    clock,
    folder::Folder,
    kept::{Kept, Stamp, forget},
    sessions::Sessions,
};
use crate::domain::remote::{DeviceId, Stay};
use std::{
    fmt, io,
    sync::{Arc, Mutex, MutexGuard},
};
use time::OffsetDateTime;
use tower_sessions::{
    SessionStore,
    session::{Id, Record},
    session_store::{Error, Result},
};

/// Sessions live in memory. A file carries the signed-in ones over a restart.
#[derive(Clone, Default)]
pub(super) struct Store(Arc<Inner>);

#[derive(Default)]
struct Inner {
    sessions: Mutex<Sessions>,
    folder: Option<Folder>,
    writing: Mutex<()>,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Store")
    }
}

fn refused() -> Error {
    Error::Backend("session unavailable".into())
}

fn load(folder: &Folder, sessions: &mut Sessions, now: Stamp) -> io::Result<()> {
    if folder.identity(super::background::UNREGISTER)?.is_some() {
        return forget(folder);
    }
    let Some(kept) = Kept::read(folder)? else {
        return Ok(());
    };
    let elapsed = kept.written.elapsed(now);
    let elapsed = elapsed.ok_or_else(|| io::Error::other("the clock went back"))?;
    for one in kept.sessions {
        sessions.resume(one, elapsed, clock::now());
    }
    Ok(())
}

impl Store {
    /// Takes the kept sessions of paired devices. Without a usable file every phone is signed out.
    pub(super) fn open(folder: Folder, stay: Stay, paired: &[DeviceId]) -> Self {
        Self::open_at(folder, stay, paired, Stamp::now())
    }

    pub(super) fn open_at(folder: Folder, stay: Stay, paired: &[DeviceId], now: Stamp) -> Self {
        let mut sessions = Sessions::default();
        sessions.set_stay(stay);
        if let Err(e) = load(&folder, &mut sessions, now) {
            eprintln!("Every phone has to sign in again: {e}");
        }
        sessions.sweep(paired, clock::now());
        sessions.mark_changed();
        let store = Self(Arc::new(Inner {
            sessions: Mutex::new(sessions),
            folder: Some(folder),
            writing: Mutex::default(),
        }));
        let _ = store.keep();
        store
    }

    pub(super) fn sessions(&self) -> Result<MutexGuard<'_, Sessions>> {
        self.0.sessions.lock().map_err(|_| refused())
    }

    /// Success means that the file holds no ended session. A failed write removes it and is due again.
    pub(super) fn keep(&self) -> io::Result<()> {
        let Some(folder) = &self.0.folder else {
            return Ok(());
        };
        let broken = || io::Error::other("session unavailable");
        let _writing = self.0.writing.lock().map_err(|_| broken())?;
        let sessions = {
            let mut sessions = self.sessions().map_err(|_| broken())?;
            if !sessions.take_change() {
                return Ok(());
            }
            sessions.to_keep(clock::now())
        };
        if Kept::new(Stamp::now(), sessions).write(folder).is_ok() {
            return Ok(());
        }
        self.sessions().map_err(|_| broken())?.mark_changed();
        forget(folder)
    }

    /// Writes the file with the latest use.
    pub(super) fn close(&self) {
        if let Ok(mut sessions) = self.sessions() {
            sessions.mark_changed();
        }
        let _ = self.keep();
    }
}

#[async_trait::async_trait]
impl SessionStore for Store {
    async fn create(&self, record: &mut Record) -> Result<()> {
        let created = self.sessions()?.create(record, clock::now());
        created.then_some(()).ok_or_else(refused)
    }

    async fn save(&self, record: &Record) -> Result<()> {
        let saved = self.sessions()?.save(record, clock::now());
        saved.then_some(()).ok_or_else(refused)
    }

    /// The session ends by its own time, not by the date of the record.
    async fn load(&self, id: &Id) -> Result<Option<Record>> {
        let data = self.sessions()?.load(*id, clock::now());
        Ok(data.map(|data| Record {
            id: *id,
            data,
            expiry_date: OffsetDateTime::UNIX_EPOCH,
        }))
    }

    async fn delete(&self, id: &Id) -> Result<()> {
        self.sessions()?.delete(*id);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
