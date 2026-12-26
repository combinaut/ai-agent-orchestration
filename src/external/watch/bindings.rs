use super::{Alert, OptionalExtension, Result, Store, Value, batch, params, queue, read};
use crate::external::claude_session::process_mark;
use crate::{domain::settings::Values, external::agents::Client, paths::Paths};
use rustix::process::{Pid, getuid, test_kill_process};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
impl Store {
    pub(crate) fn bindings(&mut self, paths: &Paths, cfg: &Values, now: i64) -> Result<()> {
        let dir = paths.claude.root().join("coordinator");
        let parked = parked(&dir.join("status"))?;
        let mut stale = vec![];
        for path in batch(&dir.join("watchers/bindings"), "json")? {
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("architect-"))
            else {
                continue;
            };
            if parked.contains(id) {
                continue;
            }
            if let Some(row) = inspect(paths, &path, id) {
                stale.push(row);
            }
        }
        if !stale.is_empty()
            && let Some(live) = workspaces(cfg)
        {
            stale.retain(|(id, _, _)| live.contains(id));
        }
        self.binding_events(stale, now)
    }
    fn binding_events(&mut self, stale: Vec<(String, String, String)>, now: i64) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut events = vec![];
        let start: i64 = tx.query_row(
            "SELECT coalesce(max(rowid),0) FROM stale_bindings",
            [],
            |r| r.get(0),
        )?;
        for (id, session, hash) in stale {
            let previous: Option<String> = tx
                .query_row(
                    "SELECT fingerprint FROM stale_bindings WHERE name=?",
                    [&id],
                    |r| r.get(0),
                )
                .optional()?;
            if previous.as_ref() != Some(&hash) {
                events.push(Alert::start(&format!("BINDING STALE {session} {id}")));
            }
            tx.execute(
                "INSERT OR REPLACE INTO stale_bindings VALUES(?,?)",
                params![id, hash],
            )?;
        }
        tx.execute("DELETE FROM stale_bindings WHERE rowid<=?", [start])?;
        tx.execute("DELETE FROM stale_bindings WHERE rowid NOT IN(SELECT rowid FROM stale_bindings ORDER BY rowid DESC LIMIT 1024)",[])?;
        queue::enqueue(&tx, "bindings", &events, now)?;
        tx.commit()?;
        Ok(())
    }
}
fn workspaces(cfg: &Values) -> Option<BTreeSet<String>> {
    let data = Client::new(cfg, None)
        .query_for(
            &["workspace", "list"],
            std::time::Duration::from_millis(500),
        )
        .ok()?;
    data["workspaces"]
        .as_array()?
        .iter()
        .map(|row| row["workspace_id"].as_str().map(str::to_owned))
        .collect()
}
fn inspect(paths: &Paths, path: &Path, id: &str) -> Option<(String, String, String)> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.uid() != getuid().as_raw() || meta.mode() & 0o7777 != 0o600 {
        return None;
    }
    let data = read(path, 65536).ok()?;
    let b: Value = serde_json::from_str(&data).ok()?;
    let pid = i32::try_from(b["pid"].as_i64()?).ok().filter(|p| *p > 0)?;
    let sid = b["session_id"].as_str()?;
    let path = paths.claude.sessions().join(format!("{pid}.json"));
    if test_kill_process(Pid::from_raw(pid)?) != Err(rustix::io::Errno::SRCH)
        && path.try_exists().ok()?
    {
        let live: Value = serde_json::from_str(&read(&path, 65536).ok()?).ok()?;
        if live["sessionId"] == sid
            && process_mark(&live).is_some_and(|mark| *mark == b["proc_start"])
            && live["messagingSocketPath"] == b["socket"]
        {
            return None;
        }
    }
    Some((
        id.into(),
        sid.split_whitespace().collect::<Vec<_>>().join("_"),
        hex::encode(Sha256::digest(data.as_bytes())),
    ))
}
fn parked(dir: &Path) -> Result<BTreeSet<String>> {
    let mut parked = BTreeSet::new();
    for p in batch(dir, "md")? {
        let Ok(text) = read(&p, 256 * 1024) else {
            continue;
        };
        parked.extend(text.lines().filter_map(|s| {
            s.strip_prefix("Paused: parked workspace=")?
                .split_whitespace()
                .next()
                .map(str::to_owned)
        }));
    }
    Ok(parked)
}
