mod delivery;
mod query;
#[cfg(test)]
mod testing;
use super::uploads;
use super::{DeviceId, Error, Log, Transaction, clock};
use crate::domain::remote::MessageEvent;
use crate::domain::remote::message::{ChatSend, ChatSent};
use axum::http::StatusCode as Code;
use rusqlite::{OptionalExtension, Result, params};
use sha2::{Digest, Sha256};

pub(super) fn migrate(db: &Transaction<'_>) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE messages(
            id TEXT PRIMARY KEY,device TEXT NOT NULL,role INTEGER NOT NULL,text TEXT,
            state TEXT NOT NULL,why TEXT,session TEXT,wakes INTEGER NOT NULL,woken INTEGER,
            made INTEGER NOT NULL,changed INTEGER NOT NULL,round INTEGER NOT NULL DEFAULT 0,digest BLOB,delivered INTEGER NOT NULL DEFAULT 0
        ) STRICT;
        PRAGMA user_version=2;",
    )
}

fn audit(db: &Transaction<'_>, id: &str, event: MessageEvent, now: i64) -> Result<()> {
    db.execute(
        "INSERT INTO events(time,event,device)
         SELECT ?1,printf('%s %s %016x %s',?2,id,role,coalesce(session,'-')),device
         FROM messages WHERE id=?3",
        (now, event.name(), id),
    )?;
    Ok(())
}

fn finish(db: &Transaction<'_>, id: &str, why: &str, now: i64, record: bool) -> Result<()> {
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

pub(super) fn cancel(db: &Transaction<'_>, device: Option<DeviceId>, record: bool) -> Result<()> {
    let device = device.map(|d| d.uuid().to_string());
    uploads::discard_drafts(db, device.as_deref())?;
    let mut query =
        db.prepare("SELECT id FROM messages WHERE state='waiting' AND (?1 IS NULL OR device=?1)")?;
    let ids = query
        .query_map([device], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>>>()?;
    for id in ids {
        finish(db, &id, "signed_out", clock::seconds(), record)?;
    }
    Ok(())
}

#[derive(Debug)]
pub(in crate::external::remote) enum Refusal {
    Status(Code),
    Missing(crate::domain::remote::message::ChatMissing),
}
impl Log {
    pub(super) fn mailbox<T>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T>,
    ) -> std::result::Result<T, Error> {
        self.change(|conn| {
            let mut db = super::begin(conn)?;
            let pending = match self.pending() {
                Ok(value) => value,
                Err(error) => return Ok(Err(error)),
            };
            if let Some(p) = &pending
                && !p.cancel_with_audit(&db)?
            {
                drop(db);
                db = super::begin(conn)?;
                p.cancel(&db, false)?;
            }
            let value = work(&db)?;
            db.commit()?;
            Ok(pending
                .map_or(Ok(()), |p| p.clear(&self.folder))
                .map(|()| value))
        })?
    }

    pub(in crate::external::remote) fn submit(
        &self,
        device: DeviceId,
        body: &ChatSend,
        now: i64,
        target: impl FnOnce() -> std::result::Result<u64, Code>,
    ) -> std::result::Result<ChatSent, Refusal> {
        self.mailbox(|db| accept(db, device, body, now, target))
            .map_err(|_| Refusal::Status(Code::SERVICE_UNAVAILABLE))?
    }
}

fn accept(
    db: &Transaction<'_>,
    device: DeviceId,
    body: &ChatSend,
    now: i64,
    target: impl FnOnce() -> std::result::Result<u64, Code>,
) -> Result<std::result::Result<ChatSent, Refusal>> {
    delivery::expire(db, now)?;
    delivery::prune(db, now)?;
    let device = device.uuid().to_string();
    let digest = digest(body);
    let sql = "SELECT device=?2 AND digest=?3 FROM messages WHERE id=?1";
    let known = db
        .query_row(sql, (&body.id, &device, digest.as_slice()), |r| {
            r.get::<_, bool>(0)
        })
        .optional()?;
    if known == Some(false) {
        return Ok(Err(Refusal::Status(Code::UNPROCESSABLE_ENTITY)));
    }
    if known.is_none() {
        let role = match target() {
            Ok(role) => role.cast_signed(),
            Err(code) => return Ok(Err(Refusal::Status(code))),
        };
        if let Some(err) = validate(db, &device, body, role, now)? {
            return Ok(Err(err));
        }
        uploads::claim::claim(db, &device, body)?;
        insert(db, &device, role, body, digest.as_slice(), now)?;
    } else if body.again {
        db.execute(
            "UPDATE messages SET wakes=0,delivered=0,woken=NULL,round=?2,changed=?2
                    WHERE id=?1 AND state='waiting' AND round<=?2-600",
            (&body.id, now),
        )?;
    }
    query::one(db, &device, &body.id, now).map(Ok)
}

fn digest(body: &ChatSend) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(body.text.trim().as_bytes());
    for id in &body.files {
        hash.update([0]);
        hash.update(id);
    }
    hash.finalize().into()
}

fn validate(
    db: &Transaction<'_>,
    device: &str,
    body: &ChatSend,
    role: i64,
    now: i64,
) -> Result<Option<Refusal>> {
    let missing = uploads::claim::missing(db, device, body, now)?;
    if !missing.is_empty() {
        return Ok(Some(Refusal::Missing(
            crate::domain::remote::message::ChatMissing { missing },
        )));
    }
    Ok((!room(db, role)?).then_some(Refusal::Status(Code::TOO_MANY_REQUESTS)))
}

fn insert(
    db: &Transaction<'_>,
    device: &str,
    role: i64,
    body: &ChatSend,
    digest: &[u8],
    now: i64,
) -> Result<()> {
    db.execute(
        "INSERT INTO messages(id,device,role,text,digest,state,wakes,made,changed,round)
             VALUES(?1,?2,?3,?4,?5,'waiting',0,?6,?6,?6)",
        params![body.id, device, role, body.text.trim(), digest, now],
    )?;
    audit(db, &body.id, MessageEvent::Sent, now)
}

fn room(db: &Transaction<'_>, role: i64) -> Result<bool> {
    let sql = "SELECT count(*)<16 AND count(*) FILTER(WHERE role=?1)<4
             FROM messages WHERE state='waiting'";
    let allowed = db.query_row(sql, [role], |r| r.get(0))?;
    if allowed {
        db.execute(
            "DELETE FROM messages WHERE id IN (SELECT id FROM messages WHERE state!='waiting'
             ORDER BY changed,rowid LIMIT max(0,(SELECT count(*) FROM messages)-999))",
            [],
        )?;
    }
    Ok(allowed)
}
