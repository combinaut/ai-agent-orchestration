use super::{clock, sessions::Sessions};
use std::sync::{Arc, Mutex, MutexGuard};
use tower_sessions::{
    SessionStore,
    session::{Id, Record},
    session_store::{Error, Result},
};

/// Sessions live in memory only, so they end with the server.
#[derive(Debug, Clone, Default)]
pub(super) struct Store(Arc<Mutex<Sessions>>);

fn refused() -> Error {
    Error::Backend("session unavailable".into())
}

impl Store {
    pub(super) fn sessions(&self) -> Result<MutexGuard<'_, Sessions>> {
        self.0.lock().map_err(|_| refused())
    }
}

#[async_trait::async_trait]
impl SessionStore for Store {
    async fn create(&self, record: &mut Record) -> Result<()> {
        let created = self.sessions()?.create(record.clone(), clock::now());
        created.then_some(()).ok_or_else(refused)
    }

    async fn save(&self, record: &Record) -> Result<()> {
        let saved = self.sessions()?.save(record, clock::now());
        saved.then_some(()).ok_or_else(refused)
    }

    async fn load(&self, id: &Id) -> Result<Option<Record>> {
        Ok(self.sessions()?.load(*id, clock::now()).cloned())
    }

    async fn delete(&self, id: &Id) -> Result<()> {
        self.sessions()?.delete(*id);
        Ok(())
    }
}
