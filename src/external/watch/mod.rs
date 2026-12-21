mod batch;
pub(crate) mod subagents;
pub(crate) use batch::batch;
mod feed;
mod native;
mod queue;
use crate::watchers::{Alert, Error, Mode, Result, State};
pub(crate) use native::send;
pub(crate) use queue::Pending;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

pub(crate) fn lock(dir: &Path, name: &str) -> Result<File> {
    fs::create_dir_all(dir)?;
    let file = File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join(format!("{name}.lock")))?;
    file.try_lock()
        .map_err(|e| Error::Invalid(format!("{name} lock: {e}")))?;
    Ok(file)
}
pub(crate) fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| Error::Invalid("missing directory".into()))?;
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
pub(crate) fn read(path: &Path, max: u64) -> Result<String> {
    let mut data = String::new();
    File::open(path)?.take(max + 1).read_to_string(&mut data)?;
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
        conn.execute_batch(include_str!("schema.sql"))?;
        Ok(Self {
            dir: dir.to_owned(),
            preview: std::env::var_os("ORCH_WATCH_PREVIEW").is_some(),
            conn,
        })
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
        Ok(row
            .map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default())
    }
    pub(crate) fn save(
        &mut self,
        mode: Mode,
        mut state: State,
        alerts: &[Alert],
        now: i64,
    ) -> Result<()> {
        let name = mode.name();
        let tx = self.conn.transaction()?;
        history(&tx, name, &mut state, alerts, now)?;
        if mode != Mode::Prs && !self.preview && !alerts.is_empty() {
            queue::enqueue(&tx, name, alerts, now)?;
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
        self.publish(name, &state)
    }
    fn publish(&self, name: &str, state: &State) -> Result<()> {
        let mut query = self
            .conn
            .prepare("SELECT seq,at,line FROM history WHERE mode=? ORDER BY seq")?;
        let events = query
            .query_map([name], |r| {
                let (seq, at, line): (i64, i64, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                Ok(json!({"seq":seq,"at":at,"line":line}))
            })?
            .collect::<rusqlite::Result<Vec<Value>>>()?;
        let lines: String = events
            .iter()
            .filter_map(|e| e["line"].as_str())
            .flat_map(|s| [s, "\n"])
            .collect();
        let data = json!({"events":events,"snapshot":state});
        atomic(
            &self.dir.join(format!("{name}.json")),
            &serde_json::to_vec(&data)?,
        )?;
        atomic(&self.dir.join(format!("{name}.alerts")), lines.as_bytes())?;
        atomic(&self.dir.join(format!("{name}.heartbeat")), b"")
    }
}
pub(crate) mod machine;
pub(crate) use feed::append;
pub(crate) mod balance;
pub(crate) mod branch;
mod health;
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
    state.seq += 1;
    let line = json!({"mode":name,"events":lines}).to_string();
    tx.execute(
        "INSERT OR REPLACE INTO history VALUES(?,?,?,?)",
        params![name, state.seq, now, line],
    )?;
    Ok(())
}
