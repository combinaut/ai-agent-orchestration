use super::{Alert, Result, Store, Transaction, Value, import, params, queue};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};

pub(super) fn restore(db: &Store, data: &mut Value, now: i64) -> Result<()> {
    if db.preview || data["pending_feed"].is_null() && data["outbox"].is_null() {
        return Ok(());
    }
    let Some(map) = data.as_object_mut() else {
        return Ok(());
    };
    let feed = map.remove("pending_feed").unwrap_or_default();
    let outbox = map.remove("outbox").unwrap_or_default();
    let fingerprint = Sha256::digest(serde_json::to_vec(&(&feed, &outbox))?);
    let tx = db.conn.unchecked_transaction()?;
    let fresh=tx.execute("INSERT INTO migration VALUES('cursor',?) ON CONFLICT(source) DO UPDATE SET fingerprint=excluded.fingerprint WHERE fingerprint!=excluded.fingerprint",[&fingerprint[..]])?;
    if fresh == 0 {
        return Ok(());
    }
    for row in outbox.as_array().into_iter().flatten().take(200) {
        native(&tx, row, now)?;
    }
    let lines = feed.as_array().or_else(|| feed["lines"].as_array());
    for line in lines
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(4096)
    {
        replay(&tx, line, &feed, now)?;
    }
    queue::enqueue(&tx, "watchers", &[], now)?;
    tx.commit()?;
    Ok(())
}
fn seconds(v: &Value) -> Option<i64> {
    let d = Duration::try_from_secs_f64(v.as_f64()?).ok()?;
    i64::try_from(d.as_secs()).ok()
}
fn native(tx: &Transaction<'_>, row: &Value, now: i64) -> Result<()> {
    let Some(at) = seconds(&row["at"]).filter(|n| *n > now - 3600) else {
        return Ok(());
    };
    let Some(text) = row["text"].as_str().filter(|s| s.len() <= 65536) else {
        return Ok(());
    };
    let binding = Path::new(row["binding"].as_str().unwrap_or_default());
    let Some(target) = binding.file_stem().and_then(|s| s.to_str()) else {
        return Ok(());
    };
    let owner = target.strip_prefix("architect-").map(str::to_owned);
    if owner.is_none() && target != "coordinator" {
        return Ok(());
    }
    let alert = Alert {
        text: text.into(),
        reason: "native".into(),
        owner,
    };
    let mut due = seconds(&row["tried"]).unwrap_or_default().min(now) + 60;
    let inode = row["watch"]["inode"].as_u64().map(u64::cast_signed);
    let end = row["watch"]["end"].as_u64().map(u64::cast_signed);
    if inode.is_some() {
        due = due.max(at.min(now) + 20);
    }
    tx.execute(
        "INSERT INTO outbox(mode,at,alert,due,inode,end) VALUES('native',?,?,?,?,?)",
        params![at.min(now), serde_json::to_string(&alert)?, due, inode, end],
    )?;
    Ok(())
}
fn replay(tx: &Transaction<'_>, line: &str, feed: &Value, now: i64) -> Result<()> {
    let Some((stamp, body)) = line.split_once(' ') else {
        return Ok(());
    };
    let Some((mode, body)) = body.split_once(": ") else {
        return Ok(());
    };
    if mode == "native" || !mode.bytes().all(|b| b.is_ascii_lowercase()) {
        return Ok(());
    }
    let Some((text, reason)) = body.rsplit_once(" (") else {
        return Ok(());
    };
    let Some(reason) = reason
        .strip_suffix(')')
        .filter(|v| matches!(*v, "start" | "clear" | "danger" | "digest"))
    else {
        return Ok(());
    };
    let at = jiff::Timestamp::strptime("%FT%T%z", stamp)
        .map_or(now, jiff::Timestamp::as_second)
        .min(now);
    if at <= now - 3600 {
        return Ok(());
    }
    let mut alert = import::parse(mode, text);
    alert.reason = reason.into();
    if reason == "clear" {
        alert.owner = None;
    }
    queue::enqueue(tx, mode, &[alert], at)?;
    if feed["fed"] == true {
        mark_fed(tx, feed)?;
    }
    Ok(())
}
fn mark_fed(tx: &Transaction<'_>, feed: &Value) -> Result<()> {
    let id = tx.last_insert_rowid();
    let inode = feed["inode"].as_u64().unwrap_or_default().cast_signed();
    tx.execute(
        "UPDATE outbox SET inode=?,end=? WHERE id=?",
        params![inode, i64::MAX, id],
    )?;
    Ok(())
}
