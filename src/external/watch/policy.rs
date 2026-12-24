use super::{Alert, OptionalExtension, Result, Store, params, queue};
use crate::domain::settings::Values;
use rusqlite::Transaction;
use std::fmt::Write;
fn key(mode: &str, a: &Alert) -> Option<String> {
    let text = &a.text;
    let prefix = mode.to_uppercase();
    if let Some(key) = text
        .strip_prefix(&format!("{prefix} READFAIL "))
        .or_else(|| text.strip_prefix(&format!("{prefix} READ RECOVERED ")))
    {
        let source = if matches!(mode, "todo" | "answers") {
            key
        } else {
            ""
        };
        return Some(format!("{mode}:readfail:{source}"));
    }
    if mode == "hog" {
        let (prefix, _) = text.split_once(" comm=")?;
        return Some(
            prefix
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    if matches!(mode, "host" | "balance") && !text.starts_with("SLOT ") {
        return Some(format!(
            "{mode}:{}",
            text.split_whitespace().nth(1).unwrap_or_default()
        ));
    }
    None
}
pub(super) fn apply(tx: &Transaction<'_>, mode: &str, events: &[Alert], now: i64) -> Result<()> {
    let mut send = vec![];
    for a in events {
        if mode == "workers" && a.text.ends_with(" closed")
            || a.text.contains("READFAIL ") && a.text.ends_with(",new)")
        {
            tx.execute(
                "INSERT INTO folded(at,text) VALUES(?,?)",
                params![now, a.text],
            )?;
            continue;
        }
        if let Some(k) = key(mode, a)
            && held(tx, &k, mode, a, now)?
        {
            continue;
        }
        send.push(a.clone());
    }
    tx.execute(
        "DELETE FROM folded WHERE id NOT IN(SELECT id FROM folded ORDER BY id DESC LIMIT 200)",
        [],
    )?;
    tx.execute(
        "DELETE FROM quiet WHERE key NOT IN(SELECT key FROM quiet ORDER BY at DESC LIMIT 1000)",
        [],
    )?;
    queue::enqueue(tx, mode, &send, now)
}
fn held(tx: &Transaction<'_>, k: &str, mode: &str, a: &Alert, now: i64) -> Result<bool> {
    if a.reason == "clear" {
        tx.execute(
            "INSERT OR IGNORE INTO quiet VALUES(?,?,?,?)",
            params![k, mode, now, serde_json::to_string(a)?],
        )?;
        return Ok(true);
    }
    let canceled = tx.execute("DELETE FROM quiet WHERE key=?", [k])?;
    Ok(canceled > 0 && a.reason != "danger")
}
impl Store {
    pub(crate) fn release(&mut self, cfg: &Values, now: i64) -> Result<()> {
        let seconds = |name: &str| cfg[name].parse::<i64>().unwrap_or(1800).clamp(0, 86400);
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM quiet WHERE at<=?", [now - 86400])?;
        tx.execute("DELETE FROM folded WHERE at<=?", [now - 86400])?;
        let due = now - seconds("ORCH_ALERT_QUIET_S");
        tx.execute("INSERT INTO outbox(mode,at,alert,due) SELECT mode,?,alert,? FROM quiet WHERE at<=? ORDER BY at",params![now,now,due])?;
        tx.execute("DELETE FROM quiet WHERE at<=?", [due])?;
        digest(&tx, now, seconds("ORCH_ALERT_DIGEST_S"))?;
        queue::enqueue(&tx, "watchers", &[], now)?;
        tx.commit()?;
        Ok(())
    }
}
fn digest(tx: &Transaction<'_>, now: i64, interval: i64) -> Result<()> {
    let first: Option<i64> = tx
        .query_row("SELECT at FROM folded ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    if first.is_none_or(|at| now - at < interval) {
        return Ok(());
    }
    let mut q = tx.prepare("SELECT text FROM folded ORDER BY id LIMIT 5")?;
    let rows = q
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let total = tx.execute("DELETE FROM folded", [])?;
    let mut shown = rows.join("; ");
    if total > 5 {
        let _ = write!(shown, "; +{} more", total - 5);
    }
    let mut alert = Alert::start(&format!("Watcher digest, {total} folded: {shown}"));
    alert.reason = "digest".into();
    queue::enqueue(tx, "watchers", &[alert], now)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hold_recurrence_and_digest() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path()).unwrap();
        let cfg = Values::from([
            ("ORCH_ALERT_QUIET_S", "20".into()),
            ("ORCH_ALERT_DIGEST_S", "30".into()),
        ]);
        let tx = db
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        apply(&tx, "host", &[Alert::clear("HOST LOAD 41")], 1).unwrap();
        apply(&tx, "host", &[Alert::start("HOST LOAD 40")], 2).unwrap();
        apply(&tx, "workers", &[Alert::clear("WORKER p1 closed")], 2).unwrap();
        tx.commit().unwrap();
        db.release(&cfg, 31).unwrap();
        assert!(db.ready(31).unwrap().is_empty());
        db.release(&cfg, 32).unwrap();
        assert_eq!(db.ready(32).unwrap()[0].alert.reason, "digest");
    }
}
