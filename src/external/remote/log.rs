mod mailbox;
pub(super) use mailbox::Refusal;
pub(super) mod uploads;
mod pending;
use super::{clock, folder::Folder};
use crate::domain::remote::{DeviceId, Event};
use rusqlite::{Connection, ErrorCode, OpenFlags, Row, Transaction, TransactionBehavior};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use time::OffsetDateTime;

const FILE: &str = "log.db";
const VERSION: i64 = 3;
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

/// How many events one look at the log shows.
const SHOWN: u32 = 50;

pub(super) struct Entry {
    pub(super) time: OffsetDateTime,
    pub(super) event: String,
    pub(super) device: Option<String>,
}

pub(super) struct Glance {
    /// Newest first.
    pub(super) entries: Vec<Entry>,
    /// The used part of the room for events.
    pub(super) percent: u32,
    /// Whether a sign-in event finds no room.
    pub(super) full: bool,
}

#[derive(Debug, thiserror::Error)]
#[error("cannot write the log {0}: {1}. Nobody can sign in. Move the file away and start again")]
pub(crate) struct Error(PathBuf, String);

/// Events in the order they happened.
pub(super) struct Log {
    uploads: uploads::Reservations,
    folder: Folder,
    max_pages: u32,
    /// Closing a file drops all locks that this process holds on it, so one event is written at a time.
    writer: Mutex<()>,
}

fn prepare(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    let version: i64 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version == 0 {
        transaction.execute_batch(SCHEMA)?;
    }
    if version <= 1 {
        mailbox::migrate(transaction)?;
    }
    match version {
        0..=2 => uploads::migrate(transaction),
        VERSION => Ok(()),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

impl Log {
    pub(super) fn new(folder: Folder, max_pages: u32) -> Self {
        Self {
            uploads: uploads::Reservations::default(),
            folder,
            max_pages,
            writer: Mutex::new(()),
        }
    }

    /// Returns after the event is on the disk.
    pub(super) fn write(&self, event: Event) -> Result<(), Error> {
        let cleanup = matches!(event, Event::SignedOut(_) | Event::LockedOut(_));
        self.change(|events| {
            if let Event::SignedOut(id) | Event::LockedOut(id) = event {
                mailbox::cancel(&events, Some(id))?;
            }
            add(&events, event)?;
            events.commit()
        })?;
        if cleanup {
            self.sweep(clock::seconds(), false)?;
        }
        Ok(())
    }

    pub(super) fn read(&self) -> Result<Glance, Error> {
        self.change(|events| self.newest(&events))
    }

    /// Changes nothing without a commit.
    fn change<T>(
        &self,
        work: impl FnOnce(Transaction<'_>) -> rusqlite::Result<T>,
    ) -> Result<T, Error> {
        let failed = |reason: String| Error(self.folder.path(FILE), reason);
        let _writer = self.writer.lock().map_err(|e| failed(e.to_string()))?;
        let file = self.folder.open_or_create(FILE);
        drop(file.map_err(|e| failed(e.to_string()))?);
        let done = self.connect().and_then(|mut db| work(begin(&mut db)?));
        done.map_err(|e| failed(e.to_string()))
    }

    fn newest(&self, db: &Transaction<'_>) -> rusqlite::Result<Glance> {
        let query = "SELECT time, event, device FROM events ORDER BY id DESC LIMIT ?1";
        let mut rows = db.prepare(query)?;
        let entries = rows.query_map([SHOWN], entry)?;
        let entries = entries.collect::<rusqlite::Result<_>>()?;
        let pages: u32 = db.pragma_query_value(None, "page_count", |row| row.get(0))?;
        let percent = (pages * 100).div_ceil(self.max_pages);
        Ok(Glance {
            entries,
            percent,
            full: is_full(db)?,
        })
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
        db.pragma_update(None, "journal_mode", "DELETE")?;
        db.pragma_update(None, "secure_delete", true)?;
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

fn entry(row: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        time: clock::utc(row.get::<_, i64>(0)?.unsigned_abs()),
        event: row.get(1)?,
        device: row.get(2)?,
    })
}

fn begin(db: &mut Connection) -> rusqlite::Result<Transaction<'_>> {
    let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    prepare(&transaction)?;
    Ok(transaction)
}

/// Tries a sign-in event, so the caller must not commit.
fn is_full(transaction: &Transaction<'_>) -> rusqlite::Result<bool> {
    let event = Event::SignedIn(DeviceId::from_random([0; 16]));
    match add(transaction, event) {
        Err(e) if e.sqlite_error_code() == Some(ErrorCode::DiskFull) => Ok(true),
        tried => tried.map(|()| false),
    }
}

fn add(transaction: &Transaction<'_>, event: Event) -> rusqlite::Result<()> {
    let time = i64::try_from(clock::since_1970()).unwrap_or(i64::MAX);
    let device = event.device().map(|id| id.uuid().to_string());
    let name = match event {
        Event::Watch(_, role, generation, _) => {
            format!("{} {role:016x}/{generation:016x}", event.name())
        }
        _ => event.name().to_owned(),
    };
    transaction.execute(
        "INSERT INTO events (time, event, device) VALUES (?1, ?2, ?3)",
        (time, name, device),
    )?;
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
