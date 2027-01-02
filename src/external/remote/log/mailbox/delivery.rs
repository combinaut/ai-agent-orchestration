use super::{Error, Log, MessageEvent, OptionalExtension, Transaction, audit, finish};
use crate::domain::remote::message::Waiting;
use rusqlite::params;

pub(super) fn expire(db: &Transaction<'_>, now: i64) -> rusqlite::Result<()> {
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

impl Log {
    pub(in crate::external::remote) fn waiting(&self, now: i64) -> Result<Vec<Waiting>, Error> {
        self.mailbox(|db| {
            expire(db, now)?;
            prune(db, now)?;
            let mut q = db.prepare(
                "SELECT id,role,session,wakes,round,coalesce(woken,0)
                 FROM messages WHERE state='waiting' ORDER BY rowid LIMIT 16",
            )?;
            q.query_map([], |r| {
                Ok(Waiting {
                    id: r.get(0)?,
                    role: r.get::<_, i64>(1)?.cast_unsigned(),
                    session: r.get(2)?,
                    wakes: r.get(3)?,
                    round: r.get(4)?,
                    woken: r.get(5)?,
                })
            })?
            .collect()
        })
    }

    pub(in crate::external::remote) fn ended(&self, id: &str, now: i64) -> Result<(), Error> {
        self.mailbox(|db| finish(db, id, "ended", now, true))?;
        self.sweep(now, false)
    }

    pub(in crate::external::remote) fn claim(
        &self,
        row: &Waiting,
        session: &str,
        now: i64,
    ) -> Result<bool, Error> {
        self.mailbox(|db| {
            let won = db.execute(
                "UPDATE messages SET session=?2,woken=?3,wakes=wakes+1
                 WHERE id=?1 AND state='waiting' AND wakes=?4 AND round=?5 AND made>?3-86400",
                params![row.id, session, now, row.wakes, row.round],
            )? == 1;

            Ok(won)
        })
    }

    pub(in crate::external::remote) fn woken(&self, row: &Waiting, now: i64) -> Result<(), Error> {
        self.mailbox(|db| {
            db.execute(
                "UPDATE messages SET delivered=1 WHERE id=?1 AND round=?2 AND state='waiting'",
                (&row.id, row.round),
            )?;
            audit(db, &row.id, MessageEvent::Woken, now)
        })
    }

    pub(in crate::external::remote) fn take(
        &self,
        id: &str,
        caller: Option<&str>,
        now: i64,
    ) -> Result<Option<String>, Error> {
        self.mailbox(|db| {
            expire(db, now)?;
            Self::expired(db, now)?;
            let select = "SELECT text FROM messages WHERE id=?1 AND state='waiting'
                          AND (?2 IS NULL OR session IS NULL OR session=?2)";
            let mut text = db
                .query_row(select, (id, caller), |r| r.get::<_, String>(0))
                .optional()?;
            if let Some(words) = &mut text {
                super::uploads::claim::append(db, id, words)?;
                let update = "UPDATE messages SET state='read',text=NULL,changed=?2,
                              session=coalesce(?3,session) WHERE id=?1";
                db.execute(update, (id, now, caller))?;
                audit(db, id, MessageEvent::Read, now)?;
            }
            Ok(text)
        })
    }
}
pub(super) fn prune(db: &Transaction<'_>, now: i64) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM messages WHERE state!='waiting' AND changed<=?1-604800",
        [now],
    )?;
    Ok(())
}
