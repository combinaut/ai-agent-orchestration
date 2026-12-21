use super::{Pending, Result, Store, params};
impl Store {
    pub(crate) fn written(
        &self,
        item: &Pending,
        pos: (u64, u64),
        due: i64,
        action: bool,
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let updated = tx.execute(
            "UPDATE outbox SET inode=?,end=?,due=? WHERE id=?",
            params![pos.0.cast_signed(), pos.1.cast_signed(), due, item.id],
        )?;
        if updated == 1 && action && item.alert.owner.is_some() {
            tx.execute(
                "INSERT OR IGNORE INTO routes(id,fallback_due) VALUES(?,?)",
                params![item.id, due + 20],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn retry(&self, id: i64, now: i64) -> Result<bool> {
        let sql = if id < 0 {
            "UPDATE routes SET fallback_due=? WHERE id=? AND fallback_due<=?"
        } else {
            "UPDATE outbox SET due=? WHERE id=? AND due<=?"
        };
        Ok(self.conn.execute(sql, params![now + 60, id.abs(), now])? == 1)
    }
    pub(crate) fn sent(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        if id < 0 {
            tx.execute("UPDATE routes SET fallback_due=NULL WHERE id=?", [-id])?;
        } else {
            tx.execute("UPDATE routes SET owner_done=1 WHERE id=?", [id])?;
        }
        tx.execute("DELETE FROM outbox WHERE id=? AND NOT EXISTS(SELECT 1 FROM routes WHERE id=outbox.id AND (owner_done=0 OR fallback_due IS NOT NULL))",[id.abs()])?;
        tx.commit()?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::watchers::{Alert, Mode, State};
    #[test]
    fn fallback_survives_full_owner_queue() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path()).unwrap();
        let mut a = Alert::start("RED a/b#1");
        a.owner = Some("w".into());
        db.save(Mode::Pulls, State::default(), &vec![a; 200], 1)
            .unwrap();
        for item in db.ready(1).unwrap() {
            db.written(&item, (11, 20), 1, true).unwrap();
            db.sent(item.id).unwrap();
        }
        let pending = db.ready(21).unwrap();
        assert_eq!(pending.len(), 200);
        assert!(pending.iter().all(|p| p.alert.owner.is_none()));
        for p in pending {
            db.sent(p.id).unwrap();
        }
        assert!(db.ready(22).unwrap().is_empty());
    }
}
