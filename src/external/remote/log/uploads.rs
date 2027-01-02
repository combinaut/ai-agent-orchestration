pub(super) mod claim;
mod disk;
mod sweep;
#[cfg(test)]
mod tests;

use super::{Folder, Log, Transaction, clock};
use crate::domain::remote::{DeviceId, message::ChatSend};
use axum::http::StatusCode as Code;
use rusqlite::{OptionalExtension, Result, params};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(in crate::external::remote) use disk::Transfer;

pub(super) fn jpeg(path: &std::path::Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".jpg");
    name.into()
}

pub(super) fn migrate(db: &Transaction<'_>) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE uploads(
        device TEXT, draft TEXT, item TEXT, name TEXT NOT NULL, size INTEGER NOT NULL,
        path TEXT UNIQUE NOT NULL, preview INTEGER NOT NULL, ready INTEGER NOT NULL,
        position INTEGER, expires INTEGER,
        PRIMARY KEY(device,draft,item)
    ) STRICT;
    CREATE TRIGGER attachment_lifetime AFTER UPDATE OF state ON messages
    BEGIN
        UPDATE uploads SET expires=CASE NEW.state WHEN 'read' THEN NEW.changed+86400 ELSE 0 END
        WHERE draft=NEW.id AND device=NEW.device AND position IS NOT NULL;
    END;
    PRAGMA user_version=3;",
    )
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::external::remote) struct Key {
    pub device: DeviceId,
    pub draft: String,
    pub item: String,
}

struct Active {
    key: Key,
    cancel: tokio::sync::watch::Sender<bool>,
    size: u64,
    preview: bool,
    path: PathBuf,
}

#[derive(Default)]
pub(super) struct Reservations {
    active: Mutex<Vec<Active>>,
    disabled: AtomicBool,
}

pub(in crate::external::remote) enum Start {
    Ready(u64),
    Write(Transfer),
    Cancelled,
    Cancelling(tokio::sync::watch::Sender<bool>),
}

const BUSY: Code = Code::SERVICE_UNAVAILABLE;
const FULL: Code = Code::INSUFFICIENT_STORAGE;
const BAD: Code = Code::UNPROCESSABLE_ENTITY;
const LARGE: Code = Code::PAYLOAD_TOO_LARGE;

impl Log {
    pub(in crate::external::remote) fn start(
        self: &Arc<Self>,
        key: Key,
        operation: Operation,
    ) -> std::result::Result<Start, Code> {
        let result = self
            .mailbox(|db| {
                let now = clock::seconds();
                self.expired(db, now)?;
                let record = db
                    .query_row(
                        "SELECT name,size,position IS NOT NULL FROM uploads
                WHERE device=?1 AND draft=?2 AND item=?3",
                        (key.device.uuid().to_string(), &key.draft, &key.item),
                        |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, i64>(1)?.cast_unsigned(),
                                r.get::<_, bool>(2)?,
                            ))
                        },
                    )
                    .optional()?;
                if let Some((name, size, claimed)) = record {
                    return existing(db, &key, operation, &name, size, claimed);
                }
                Ok(self.reserve(db, key, operation))
            })
            .map_err(|_| BUSY)??;
        if matches!(result, Start::Cancelled) {
            self.sweep(clock::seconds(), false).map_err(|_| BUSY)?;
        }
        Ok(result)
    }

    fn reserve(
        self: &Arc<Self>,
        db: &Transaction<'_>,
        key: Key,
        op: Operation,
    ) -> std::result::Result<Start, Code> {
        let mut slots = self.uploads.active.lock().map_err(|_| BUSY)?;
        if matches!(op, Operation::Upload(..)) && self.uploads.disabled.load(Ordering::Acquire) {
            return Err(FULL);
        }
        let active = slots.iter().find(|a| a.key == key);
        if matches!(op, Operation::Cancel) {
            if let Some(a) = active {
                a.cancel.send_replace(true);
                return Ok(Start::Cancelling(a.cancel.clone()));
            }
            return Ok(Start::Cancelled);
        }
        if active.is_some() {
            return Err(Code::CONFLICT);
        }
        let Operation::Upload(name, size) = op else {
            return Err(Code::NOT_FOUND);
        };
        if slots.iter().any(|a| a.key.device == key.device) || slots.len() >= 2 {
            return Err(Code::TOO_MANY_REQUESTS);
        }
        disk::begin(self, db, &mut slots, key, name, size).map(Start::Write)
    }
}

pub(in crate::external::remote) enum Operation {
    Upload(String, u64),
    Check,
    Cancel,
}

fn existing(
    db: &Transaction<'_>,
    key: &Key,
    op: Operation,
    name: &str,
    size: u64,
    claimed: bool,
) -> Result<std::result::Result<Start, Code>> {
    match op {
        Operation::Upload(n, s) if n != name || s != size => Ok(Err(BAD)),
        Operation::Cancel if claimed => Ok(Err(Code::CONFLICT)),
        Operation::Cancel => {
            db.execute(
                "UPDATE uploads SET expires=0 WHERE device=?1 AND draft=?2 AND item=?3",
                (key.device.uuid().to_string(), &key.draft, &key.item),
            )?;
            Ok(Ok(Start::Cancelled))
        }
        _ => Ok(Ok(Start::Ready(size))),
    }
}

pub(super) fn discard_drafts(db: &Transaction<'_>, device: Option<&str>) -> Result<()> {
    db.execute("DELETE FROM cards WHERE ?1 IS NULL OR device=?1", [device])?;
    db.execute(
        "UPDATE uploads SET expires=0 WHERE position IS NULL AND device=?1",
        [device],
    )?;
    Ok(())
}
