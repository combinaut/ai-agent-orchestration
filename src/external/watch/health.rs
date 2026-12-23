use super::{Alert, Mode, OptionalExtension, Result, Store, params, queue};
use rusqlite::TransactionBehavior::Immediate;
impl Store {
    pub(crate) fn outcome(&mut self, mode: Mode, ok: bool, now: i64) -> Result<()> {
        let name = mode.name();
        let mut state = self.load(mode, now)?;
        let tx = self.conn.transaction_with_behavior(Immediate)?;
        let failures = tx
            .query_row(
                "SELECT fails FROM health WHERE mode=? AND at>?",
                params![name, now - 86400],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .unwrap_or_default();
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
    pub(crate) fn stale(&mut self, now: i64) -> Result<()> {
        let tx = self.conn.transaction_with_behavior(Immediate)?;
        let names = {
            let mut q=tx.prepare("SELECT mode FROM health WHERE stale=0 AND at+CASE WHEN mode='audit' THEN 4500 ELSE 900 END < ?")?;
            q.query_map([now], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        for name in names {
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
