use super::{clock, folder::Folder};
use crate::domain::remote::Event;
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

const FILE: &str = "log.db";
const VERSION: i64 = 1;
const PAGE_BYTES: u32 = 4096;
const WRITER_WAIT: Duration = Duration::from_secs(1);
/// 32 MiB with room for the journal.
pub(super) const MAX_PAGES: u32 = 32 * 1024 * 1024 / PAGE_BYTES - 64;
const SCHEMA: &str = "
    CREATE TABLE events (
        id INTEGER PRIMARY KEY, time INTEGER NOT NULL, event TEXT NOT NULL, device TEXT
    ) STRICT;
    CREATE TRIGGER no_update BEFORE UPDATE ON events
        BEGIN SELECT RAISE(ABORT, 'events cannot be changed'); END;
    CREATE TRIGGER no_delete BEFORE DELETE ON events
        BEGIN SELECT RAISE(ABORT, 'events cannot be deleted'); END;
    PRAGMA user_version = 1;
";

#[derive(Debug, thiserror::Error)]
#[error("cannot write the log {0}: {1}. Nobody can sign in. Move the file away and start again")]
pub(crate) struct Error(PathBuf, String);

/// Events in the order they happened.
pub(super) struct Log {
    folder: Folder,
    max_pages: u32,
    /// Closing a file drops all locks that this process holds on it, so one event is written at a time.
    writer: Mutex<()>,
}

fn prepare(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    match transaction.pragma_query_value(None, "user_version", |row| row.get(0))? {
        0 => transaction.execute_batch(SCHEMA),
        VERSION => Ok(()),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

impl Log {
    pub(super) fn new(folder: Folder, max_pages: u32) -> Self {
        Self {
            folder,
            max_pages,
            writer: Mutex::new(()),
        }
    }

    /// Returns after the event is on the disk.
    pub(super) fn write(&self, event: Event) -> Result<(), Error> {
        let failed = |reason: String| Error(self.folder.path(FILE), reason);
        let _writer = self.writer.lock().map_err(|e| failed(e.to_string()))?;
        let file = self.folder.open_or_create(FILE);
        drop(file.map_err(|e| failed(e.to_string()))?);
        let written = self.connect().and_then(|mut db| insert(&mut db, event));
        written.map_err(|e| failed(e.to_string()))
    }

    /// Waits for a short time only, so a stuck log cannot keep the server running.
    pub(super) fn write_stopped(self: Arc<Self>) {
        let (done, written) = mpsc::channel();
        thread::spawn(move || {
            let _ = self.write(Event::Stopped);
            let _ = done.send(());
        });
        let _ = written.recv_timeout(WRITER_WAIT);
    }

    fn connect(&self) -> rusqlite::Result<Connection> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(self.folder.path(FILE), flags)?;
        db.busy_timeout(WRITER_WAIT)?;
        db.pragma_update(None, "synchronous", "EXTRA")?;
        db.pragma_update(None, "fullfsync", true)?;
        db.query_row(
            &format!("PRAGMA max_page_count = {}", self.max_pages),
            [],
            |_| Ok(()),
        )?;
        Ok(db)
    }
}

fn insert(db: &mut Connection, event: Event) -> rusqlite::Result<()> {
    let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    prepare(&transaction)?;
    let time = i64::try_from(clock::since_1970()).unwrap_or(i64::MAX);
    let device = event.device().map(|id| id.uuid().to_string());
    transaction.execute(
        "INSERT INTO events (time, event, device) VALUES (?1, ?2, ?3)",
        (time, event.name(), device),
    )?;
    transaction.commit()
}

#[cfg(test)]
pub(super) mod tests;
