use super::{Alert, Mode, OptionalExtension, Result, Store, params, queue};
use rusqlite::TransactionBehavior::Immediate;
pub(super) fn grace(name: &str) -> u64 {
    match name {
        "audit" => 4500,
        "update" => 1020,
        _ => 900,
    }
}
impl Store {
    pub(crate) fn outcome(&mut self, mode: Mode, ok: bool, now: i64) -> Result<()> {
        let name = mode.name();
        let mut state = self.load(mode, now)?;
        let tx = self.conn.transaction_with_behavior(Immediate)?;
        if ok {
            recovered(&tx, name, now)?;
        }
        let failures = failures(&tx, name, now)?;
        let next = if ok { 0 } else { (failures + 1).min(3) };
        let event = notice(name, failures, next);
        tx.execute(
            "INSERT OR REPLACE INTO health VALUES(?,?,?,0)",
            params![name, next, now],
        )?;
        if let Some(a) = event {
            let alerts = [a];
            super::history(&tx, name, &mut state, &alerts, now)?;
            super::cursor::advance(&tx, name, state.seq, now)?;
            let data = serde_json::to_string(&state)?;
            tx.execute(
                "INSERT OR REPLACE INTO scans VALUES(?,?,?)",
                params![name, now, data],
            )?;
            queue::enqueue(&tx, name, &alerts, now)?;
        }
        tx.commit()?;
        if !ok || failures >= 3 {
            self.publish(name, &state, next)?;
        }
        Ok(())
    }
    pub(super) fn file_heartbeat(&self, name: &str, stamp: Option<i64>, now: i64) -> Result<()> {
        let tx = self.write_transaction()?;
        let at = stamp.unwrap_or(now);
        tx.execute(
            "INSERT OR IGNORE INTO health VALUES(?,0,?,0)",
            params![name, at],
        )?;
        if stamp.is_some() {
            let changed = tx.execute(
                "UPDATE health SET at=? WHERE mode=? AND at<?",
                params![at, name, at],
            )?;
            if changed == 1 {
                recovered(&tx, name, now)?;
                tx.execute("UPDATE health SET stale=0 WHERE mode=?", [name])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn startup_grace(&self, now: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE health SET at=? WHERE stale=0 AND at<?",
            params![now, now - 900],
        )?;
        Ok(())
    }
    pub(crate) fn stale(&mut self, now: i64) -> Result<()> {
        let tx = self.conn.transaction_with_behavior(Immediate)?;
        let names = {
            let mut q = tx.prepare("SELECT mode,at FROM health WHERE stale=0 AND at+900 < ?")?;
            q.query_map([now], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (name, at) in names {
            if now.saturating_sub(at).unsigned_abs() <= grace(&name) {
                continue;
            }
            let changed = tx.execute(
                "UPDATE health SET stale=1 WHERE mode=? AND stale=0",
                [&name],
            )?;
            if changed == 1 {
                queue::enqueue(
                    &tx,
                    &name,
                    &[Alert::start(&format!("{name} HEARTBEAT STALE"))],
                    now,
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
fn failures(tx: &rusqlite::Transaction<'_>, name: &str, now: i64) -> Result<i64> {
    Ok(tx
        .query_row(
            "SELECT fails FROM health WHERE mode=? AND at>?",
            params![name, now - 86400],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_default())
}

fn recovered(tx: &rusqlite::Transaction<'_>, name: &str, now: i64) -> Result<()> {
    let stale: bool = tx
        .query_row("SELECT stale FROM health WHERE mode=?", [name], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or(false);
    if !stale {
        return Ok(());
    }
    let start = serde_json::to_string(&Alert::start(&format!("{name} HEARTBEAT STALE")))?;
    tx.execute(
        "DELETE FROM outbox WHERE mode=? AND alert=?",
        params![name, start],
    )?;
    queue::enqueue(
        tx,
        name,
        &[Alert::clear(&format!("{name} HEARTBEAT RECOVERED"))],
        now,
    )
}

fn notice(name: &str, failures: i64, next: i64) -> Option<Alert> {
    match (failures, next) {
        (2, 3) => Some(Alert::start(&format!(
            "{name} read failed 3 times (ScanError)"
        ))),
        (3, 0) => Some(Alert::clear(&format!("{name} READ RECOVERED"))),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::{Connection, TransactionBehavior};
    use std::cell::Cell;

    thread_local! {
        static WAITED_FOR_WRITER: Cell<bool> = const { Cell::new(false) };
    }

    #[test]
    fn outcome_waits_for_writer_and_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path()).unwrap();
        let writer = Connection::open(dir.path().join("state.db")).unwrap();
        let lock =
            rusqlite::Transaction::new_unchecked(&writer, TransactionBehavior::Immediate).unwrap();
        db.conn
            .busy_handler(Some(|_| {
                WAITED_FOR_WRITER.set(true);
                false
            }))
            .unwrap();

        let error = db.outcome(Mode::Host, true, 1).unwrap_err();
        assert!(error.database_busy());
        assert!(WAITED_FOR_WRITER.get());

        lock.commit().unwrap();
        db.outcome(Mode::Host, true, 2).unwrap();
    }

    #[test]
    fn failure_streak_and_heartbeat() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path()).unwrap();
        for n in 1..=4 {
            db.outcome(Mode::Host, false, n).unwrap();
        }
        assert_eq!(db.ready(5).unwrap().len(), 1);
        db.outcome(Mode::Host, true, 5).unwrap();
        db.stale(905).unwrap();
        assert_eq!(db.ready(905).unwrap().len(), 2);
        db.stale(906).unwrap();
        db.stale(907).unwrap();
        assert_eq!(db.ready(907).unwrap().len(), 3);
    }
}

#[cfg(test)]
mod recovery_tests;
