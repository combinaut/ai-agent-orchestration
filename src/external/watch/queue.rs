use super::{Alert, Result, Store, params};
use rusqlite::Transaction;

pub(super) fn enqueue(tx: &Transaction<'_>, name: &str, alerts: &[Alert], now: i64) -> Result<()> {
    let mut insert = tx.prepare("INSERT INTO outbox(mode,at,alert,due) VALUES(?,?,?,?)")?;
    for a in alerts {
        if a.reason == "clear" && a.text.starts_with("WORKER WAITING ") {
            cancel_waiting(tx, &a.text)?;
        }
        let body = serde_json::to_string(a)?;
        if a.reason == "wake"
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM outbox WHERE alert=? AND at>?)",
                params![body, now - 3600],
                |r| r.get::<_, bool>(0),
            )?
        {
            continue;
        }
        insert.execute(params![name, now, body, now])?;
    }
    let dropped=tx.execute("DELETE FROM outbox WHERE at<=? OR id NOT IN (SELECT id FROM outbox ORDER BY id DESC LIMIT 200)",[now-3600])?;
    if dropped > 0 {
        eprintln!("watch: expired or evicted {dropped} alerts");
    }
    Ok(())
}
pub(crate) struct Pending {
    pub(crate) id: i64,
    pub(crate) mode: String,
    pub(crate) at: i64,
    pub(crate) alert: Alert,
    pub(crate) position: Option<(u64, u64)>,
}
impl Store {
    pub(crate) fn ready(&self, now: i64) -> Result<Vec<Pending>> {
        self.conn
            .execute("DELETE FROM outbox WHERE at<=?", [now - 3600])?;
        let mut q = self.conn.prepare(include_str!("ready.sql"))?;
        let mut rows = q.query([now])?;
        let mut entries = Vec::new();
        while let Some(r) = rows.next()? {
            let inode: Option<i64> = r.get(4)?;
            let end: Option<i64> = r.get(5)?;
            let id: i64 = r.get(0)?;
            let mut alert: Alert = serde_json::from_str(&r.get::<_, String>(3)?)?;
            if id < 0 {
                alert.owner = None;
            }
            entries.push(Pending {
                id,
                mode: r.get(1)?,
                at: r.get(2)?,
                alert,
                position: inode
                    .zip(end)
                    .map(|(i, e)| (i.cast_unsigned(), e.cast_unsigned())),
            });
        }
        Ok(entries)
    }
}
fn cancel_waiting(tx: &Transaction<'_>, text: &str) -> Result<()> {
    let Some(id) = text.split_whitespace().find(|v| v.starts_with("session=")) else {
        return Ok(());
    };
    tx.execute("DELETE FROM outbox WHERE mode='workers' AND instr(alert, 'WORKER WAITING ')>0 AND instr(alert,?)>0 AND instr(alert,' ESCALATE ')>0",[format!(" {id} ")])?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::watchers::{Mode, State};
    #[test]
    fn owner_receipt_keeps_coordinator_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path()).unwrap();
        let mut a = Alert::start("RED repo#1");
        a.owner = Some("test".into());
        db.save(Mode::Pulls, State::default(), &[a], 100).unwrap();
        let item = db.ready(100).unwrap().pop().unwrap();
        db.follow(|_| Ok(())).unwrap();
        let pos = db.post("action", false).unwrap();
        db.written(&item, pos, 100, true).unwrap();
        db.sent(item.id).unwrap();
        assert!(db.ready(119).unwrap().is_empty());
        let pending = db.ready(120).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].alert.owner, None);
        assert_eq!(pending[0].position, Some(pos));
        assert!(!db.acknowledged(pos));
        db.follow(|_| Ok(())).unwrap();
        assert!(db.acknowledged(pos));
    }
    #[test]
    fn burst_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Store::open(dir.path()).unwrap();
        let alerts = (0..300)
            .map(|n| Alert {
                text: n.to_string(),
                reason: "start".into(),
                owner: None,
            })
            .collect::<Vec<_>>();
        open()
            .save(Mode::Answers, State::default(), &alerts, 100)
            .unwrap();
        let batch = open().ready(100).unwrap();
        assert_eq!(batch.len(), 200);
        assert_eq!(batch[0].alert.text, "100");
        let id = batch[0].id;
        assert!(open().retry(id, 100).unwrap());
        assert_eq!(open().ready(159).unwrap().len(), 199);
        assert!(open().ready(160).unwrap().iter().any(|v| v.id == id));
        open().sent(id).unwrap();
        assert_eq!(open().ready(3699).unwrap().len(), 199);
        assert!(open().ready(3700).unwrap().is_empty());
    }
}
