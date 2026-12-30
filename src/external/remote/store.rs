use std::{collections::HashMap, sync::Arc};
use time::OffsetDateTime;
use tokio::sync::Mutex;
use tower_sessions::{
    SessionStore,
    session::{Id, Record},
    session_store::{Error, Result},
};

#[derive(Debug, Clone, Default)]
pub(super) struct Store(Arc<Mutex<HashMap<Id, Record>>>);

#[async_trait::async_trait]
impl SessionStore for Store {
    async fn create(&self, record: &mut Record) -> Result<()> {
        let mut rows = self.0.lock().await;
        let now = OffsetDateTime::now_utc();
        rows.retain(|_, row| row.expiry_date > now);
        if rows.len() >= 32 || rows.contains_key(&record.id) {
            return Err(Error::Backend("session unavailable".into()));
        }
        rows.insert(record.id, record.clone());
        Ok(())
    }

    async fn save(&self, _: &Record) -> Result<()> {
        Err(Error::Backend("session changes require rotation".into()))
    }

    async fn load(&self, id: &Id) -> Result<Option<Record>> {
        Ok(self
            .0
            .lock()
            .await
            .get(id)
            .filter(|row| row.expiry_date > OffsetDateTime::now_utc())
            .cloned())
    }

    async fn delete(&self, id: &Id) -> Result<()> {
        self.0.lock().await.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record {
            id: Id::default(),
            data: HashMap::default(),
            expiry_date: OffsetDateTime::now_utc() + time::Duration::minutes(5),
        }
    }

    #[test]
    fn expired_session_is_unavailable() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let store = Store::default();
                let mut row = record();
                row.data.insert("verified".into(), true.into());
                row.expiry_date = OffsetDateTime::UNIX_EPOCH;
                store.create(&mut row).await.unwrap();
                assert!(store.load(&row.id).await.unwrap().is_none());
            });
    }

    #[test]
    fn session_capacity_recovers_after_delete() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let store = Store::default();
                let mut first = record();
                store.create(&mut first).await.unwrap();
                for i in 1..64 {
                    assert_eq!(store.create(&mut record()).await.is_ok(), i < 32);
                }
                store.delete(&first.id).await.unwrap();
                store.create(&mut record()).await.unwrap();
            });
    }
}
