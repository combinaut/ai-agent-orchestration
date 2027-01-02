use super::{Error, Log, MessageEvent, audit, finish, prune};
use crate::domain::remote::message::Waiting;
pub(super) use crate::external::inbox::db::expire;
use crate::external::{inbox::db, native_message};
use rusqlite::params;
use sha2::{Digest, Sha256};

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
        self.mailbox(|db| finish(db, id, "ended", now, true))
    }

    #[cfg(test)]
    pub(in crate::external::remote) fn claim(
        &self,
        row: &Waiting,
        session: &str,
        now: i64,
    ) -> Result<bool, Error> {
        self.claim_wake(
            row,
            session,
            now,
            &crate::external::remote::peers::notice(&row.id, row.wakes + 1).unwrap(),
        )
    }

    pub(in crate::external::remote) fn claim_wake(
        &self,
        row: &Waiting,
        session: &str,
        now: i64,
        wake: &str,
    ) -> Result<bool, Error> {
        self.mailbox(|db| {
            let won = db.execute(
                "UPDATE messages SET session=?2,woken=?3,wakes=wakes+1
                 WHERE id=?1 AND state='waiting' AND wakes=?4 AND round=?5 AND made>?3-86400",
                params![row.id, session, now, row.wakes, row.round],
            )? == 1;

            if won {
                remember(db, row, wake)?;
            }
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
        self.mailbox(|db| db::take(db, id, caller, now))
    }
}

fn remember(db: &rusqlite::Transaction<'_>, row: &Waiting, wake: &str) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS wakes(
        digest BLOB PRIMARY KEY,id TEXT NOT NULL,attempt INTEGER NOT NULL, UNIQUE(id,attempt)
    ) STRICT;
    CREATE TRIGGER IF NOT EXISTS forget_wakes AFTER UPDATE OF state,round,session ON messages
    WHEN NEW.state!='waiting' OR NEW.round!=OLD.round OR NEW.session IS NOT OLD.session
    BEGIN DELETE FROM wakes WHERE id=OLD.id; END;",
    )?;
    let digest = Sha256::digest(native_message::watcher_message(wake).as_bytes());
    db.execute(
        "INSERT OR REPLACE INTO wakes(digest,id,attempt) VALUES(?1,?2,?3)",
        (digest.as_slice(), &row.id, row.wakes + 1),
    )?;
    Ok(())
}
