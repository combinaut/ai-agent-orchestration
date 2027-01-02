use crate::domain::inbox::MessageEvent;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Result, Transaction};
use std::{fs::Metadata, io, os::unix::fs::MetadataExt, path::Path, time::Duration};

pub(crate) const FILE: &str = "log.db";
pub(crate) const VERSION: i64 = 2;

pub(crate) fn refuse(path: &Path, reason: &str) -> io::Error {
    io::Error::other(format!("{}: {reason}", path.display()))
}

pub(crate) fn private(path: &Path, meta: &Metadata) -> io::Result<()> {
    if meta.uid() != rustix::process::geteuid().as_raw() {
        return Err(refuse(path, "belongs to another user"));
    }
    if meta.mode() & 0o077 != 0 {
        return Err(refuse(path, "other users have access"));
    }
    Ok(())
}

pub(crate) const PAGE_BYTES: u32 = 4096;
/// 32 MiB with room for the journal.
pub(crate) const MAX_PAGES: u32 = 32 * 1024 * 1024 / PAGE_BYTES - 64;

pub(crate) fn connect(path: &Path, max_pages: u32, wait: Duration) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(path, flags)?;
    db.busy_timeout(wait)?;
    db.pragma_update(None, "journal_mode", "DELETE")?;
    db.pragma_update(None, "secure_delete", true)?;
    db.pragma_update(None, "synchronous", "EXTRA")?;
    db.pragma_update(None, "fullfsync", true)?;
    db.query_row(&format!("PRAGMA max_page_count = {max_pages}"), [], |_| {
        Ok(())
    })?;
    Ok(db)
}

pub(crate) fn audit(db: &Transaction<'_>, id: &str, event: MessageEvent, now: i64) -> Result<()> {
    db.execute(
        "INSERT INTO events(time,event,device)
         SELECT ?1,printf('%s %s %016x %s',?2,id,role,coalesce(session,'-')),device
         FROM messages WHERE id=?3",
        (now, event.name(), id),
    )?;
    Ok(())
}

pub(crate) fn finish(
    db: &Transaction<'_>,
    id: &str,
    why: &str,
    now: i64,
    record: bool,
) -> Result<()> {
    if db.execute(
        "UPDATE messages SET state='not_sent',text=NULL,why=?2,changed=?3
         WHERE id=?1 AND state='waiting'",
        (id, why, now),
    )? != 0
        && record
    {
        audit(db, id, MessageEvent::NotSent, now)?;
    }
    Ok(())
}

pub(crate) fn expire(db: &Transaction<'_>, now: i64) -> rusqlite::Result<()> {
    let mut query =
        db.prepare("SELECT id FROM messages WHERE state='waiting' AND made<=?1-86400")?;
    let ids = query
        .query_map([now], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in ids {
        finish(db, &id, "expired", now, true)?;
    }
    Ok(())
}

pub(crate) fn take(
    db: &Transaction<'_>,
    id: &str,
    caller: Option<&str>,
    now: i64,
) -> Result<Option<String>> {
    expire(db, now)?;
    let select = "SELECT text FROM messages WHERE id=?1 AND state='waiting'
        AND (?2 IS NULL OR session IS NULL OR session=?2)
        AND length(CAST(text AS BLOB)) BETWEEN 1 AND 4096";
    let text = db
        .query_row(select, (id, caller), |r| r.get::<_, String>(0))
        .optional()?;
    if text.is_some() {
        db.execute(
            "UPDATE messages SET state='read',text=NULL,changed=?2,
                    session=coalesce(?3,session) WHERE id=?1",
            (id, now, caller),
        )?;
        audit(db, id, MessageEvent::Read, now)?;
    }
    Ok(text)
}
