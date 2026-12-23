mod batch;
mod bindings;
mod cursor;
mod export;
mod feed;
pub(crate) mod log;
mod native;
mod policy;
mod queue;
pub(crate) mod reader;
mod routes;
pub(crate) mod subagents;
use crate::watchers::{Alert, Error, Mode, Result, State};
use rusqlite::{
    Connection, OptionalExtension, Transaction, TransactionBehavior::Immediate, params,
};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
pub(crate) use {batch::batch, feed::append, native::send, queue::Pending};

mod locks;
pub(crate) use locks::lock;
fn owner_chars(owner: &str) -> bool {
    owner
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
pub(crate) fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| Error::Invalid("missing directory".into()))?;
    super::publish::replace_synced(dir, path, data)?;
    Ok(())
}
pub(crate) fn read(path: &Path, max: u64) -> Result<String> {
    String::from_utf8(read_bytes(path, max)?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e).into())
}
pub(crate) fn read_bytes(path: &Path, max: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut data)?;
    if data.len() as u64 > max {
        return Err(Error::Invalid(format!("oversized {}", path.display())));
    }
    Ok(data)
}
pub(crate) fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let rows = match fs::read_dir(dir) {
        Ok(rows) => rows,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut paths = rows
        .take(4097)
        .map(|e| e.map(|f| f.path()))
        .collect::<io::Result<Vec<_>>>()?;
    if paths.len() > 4096 {
        return Err(Error::Invalid("directory exceeds 4096 entries".into()));
    }
    paths.sort();
    Ok(paths)
}

pub(crate) struct Store {
    pub(crate) preview: bool,
    pub(crate) dir: PathBuf,
    conn: Connection,
}
impl Store {
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        let file = dir.join("state.db");
        File::options()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&file)?;
        let conn = Connection::open(file)?;
        conn.busy_timeout(Duration::from_secs(2))?;
        let tx = Transaction::new_unchecked(&conn, Immediate)?;
        tx.execute_batch(include_str!("schema.sql"))?;
        tx.commit()?;
        Ok(Self {
            dir: dir.to_owned(),
            preview: std::env::var_os("ORCH_WATCH_PREVIEW").is_some(),
            conn,
        })
    }
    fn write_transaction(&self) -> rusqlite::Result<Transaction<'_>> {
        Transaction::new_unchecked(&self.conn, Immediate)
    }
    pub(crate) fn load(&self, mode: Mode, now: i64) -> Result<State> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT data FROM scans WHERE mode=? AND at>?",
                params![mode.name(), now - 86400],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(s) = row {
            return Ok(serde_json::from_str(&s)?);
        }
        if matches!(mode, Mode::Feed | Mode::Inbox | Mode::Focus | Mode::Usage) {
            return Ok(State::default());
        }
        self.seed(mode.name(), now)
    }
    pub(crate) fn save(
        &mut self,
        mode: Mode,
        state: State,
        alerts: &[Alert],
        now: i64,
    ) -> Result<()> {
        self.save_with_delivery(mode, state, alerts, alerts, now)
    }
    pub(crate) fn save_with_delivery(
        &mut self,
        mode: Mode,
        mut state: State,
        alerts: &[Alert],
        delivery: &[Alert],
        now: i64,
    ) -> Result<()> {
        let name = mode.name();
        let tx = self.conn.transaction_with_behavior(Immediate)?;
        history(&tx, name, &mut state, alerts, now)?;
        cursor::advance(&tx, name, state.seq, now)?;
        if mode != Mode::Prs && !self.preview && !delivery.is_empty() {
            policy::apply(&tx, name, delivery, now)?;
        }
        let data = serde_json::to_string(&state)?;
        if data.len() > 8 * 1024 * 1024 {
            return Err(Error::Invalid("checkpoint exceeds 8 MiB".into()));
        }
        tx.execute(
            "INSERT OR REPLACE INTO scans VALUES(?,?,?)",
            params![name, now, data],
        )?;
        tx.execute(
            "DELETE FROM history WHERE mode=? AND (at<=? OR seq<=?)",
            params![name, now - 3600, state.seq.saturating_sub(100)],
        )?;
        tx.execute("DELETE FROM history WHERE mode=? AND seq IN (SELECT seq FROM (SELECT seq,sum(length(cast(line AS blob))) OVER (ORDER BY seq DESC) AS bytes FROM history WHERE mode=?) WHERE bytes>1048576 AND seq<?)",params![name,name,state.seq])?;
        tx.commit()?;
        if self.preview {
            preview(name, alerts, now);
        }
        self.publish(name, &state, 0)
    }
}
pub(crate) mod balance;
pub(crate) mod branch;
mod health;
pub(crate) mod machine;
pub(crate) mod pulls;
pub(crate) mod quota;
pub(crate) mod roster;
pub(crate) mod sensors;
pub(crate) mod wake;
fn preview(name: &str, alerts: &[Alert], now: i64) {
    for a in alerts.iter().filter(|a| a.reason != "wake") {
        println!("{}", a.line(name, now));
    }
}

fn history(
    tx: &rusqlite::Transaction<'_>,
    name: &str,
    state: &mut State,
    alerts: &[Alert],
    now: i64,
) -> Result<()> {
    let lines: Vec<_> = alerts
        .iter()
        .filter(|a| a.reason != "wake")
        .map(|a| &a.text)
        .collect();
    if lines.is_empty() {
        return Ok(());
    }
    state.seq = state
        .seq
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("sequence exhausted".into()))?;
    let line = json!({"mode":name,"events":lines}).to_string();
    tx.execute(
        "INSERT OR REPLACE INTO history VALUES(?,?,?,?)",
        params![name, state.seq, now, line],
    )?;
    Ok(())
}
pub(crate) mod bind;
