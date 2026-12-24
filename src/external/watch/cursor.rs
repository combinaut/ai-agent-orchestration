mod import;
mod pending;
mod seed;
use super::{
    Alert, Mode, OptionalExtension, Result, State, Store, Value, atomic, json, params, queue, read,
};
use import::import;
use rusqlite::Transaction;
const MAX_CURSOR_BYTES: u64 = 8 * 1024 * 1024;

fn seconds(value: &Value) -> Option<i64> {
    let duration = std::time::Duration::try_from_secs_f64(value.as_f64()?).ok()?;
    i64::try_from(duration.as_secs()).ok()
}

const CURSOR: &str = "coordinator-deliver.cursor";
pub(super) fn advance(tx: &Transaction<'_>, name: &str, seq: i64, now: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO cursors VALUES(?,?,?) ON CONFLICT(mode) DO UPDATE SET seq=excluded.seq",
        params![name, seq, now],
    )?;
    Ok(())
}
impl Store {
    pub(crate) fn sync_cursor(&self, now: i64, configured: bool) -> Result<()> {
        let path = self.dir.join(self.cursor_name());
        let mut data = if path.try_exists()? {
            serde_json::from_str::<Value>(&read(&path, MAX_CURSOR_BYTES)?)?
        } else {
            json!({})
        };
        if !data.is_object() {
            return Err(super::Error::Invalid(format!(
                "{}: expected a JSON object",
                path.display()
            )));
        }
        pending::restore(self, &mut data, now)?;
        self.sync_modes(&mut data, now, configured)?;
        atomic(&path, &serde_json::to_vec(&data)?)
    }
    fn sync_modes(&self, data: &mut Value, now: i64, configured: bool) -> Result<()> {
        for mode in [
            Mode::Context,
            Mode::Workers,
            Mode::Host,
            Mode::Hog,
            Mode::Balance,
            Mode::Todo,
            Mode::Answers,
            Mode::Audit,
            Mode::Pulls,
        ] {
            if !configured && matches!(mode, Mode::Audit | Mode::Pulls) {
                self.conn
                    .execute("DELETE FROM health WHERE mode=?", [mode.name()])?;
                continue;
            }
            let name = mode.name();
            match self.replay(name, &data[name], now) {
                Err(e) if e.database_busy() => return Err(e),
                Err(e) => {
                    eprintln!("watch: reading {name}: {e}");
                    continue;
                }
                Ok(()) => {}
            }
            self.heartbeat(name, now)?;
            let (seq,since,stale):(i64,i64,bool)=self.conn.query_row("SELECT seq,since,coalesce(stale,0) FROM cursors LEFT JOIN health USING(mode) WHERE mode=?",[name],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            data[name] = json!({"seq":seq,"since":since,"stale":stale});
        }
        Ok(())
    }
    fn cursor_name(&self) -> &'static str {
        if self.preview {
            "preview.cursor"
        } else {
            CURSOR
        }
    }
    fn heartbeat(&self, name: &str, now: i64) -> Result<()> {
        let at = self
            .dir
            .join(format!("{name}.heartbeat"))
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_secs()).ok())
            .unwrap_or(now)
            .min(now);
        self.conn.execute(
            "INSERT OR IGNORE INTO health VALUES(?,0,?,0)",
            params![name, at],
        )?;
        if at < now {
            self.conn.execute(
                "UPDATE health SET at=?, stale=0 WHERE mode=? AND at<?",
                params![at, name, at],
            )?;
        }
        Ok(())
    }
    fn replay(&self, name: &str, prior: &Value, now: i64) -> Result<()> {
        let managed: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM scans WHERE mode=?)",
            [name],
            |r| r.get(0),
        )?;
        if managed {
            self.conn.execute(
                "INSERT OR IGNORE INTO cursors VALUES(?,?,?)",
                params![name, 0, now],
            )?;
            return Ok(());
        }
        let path = self.dir.join(format!("{name}.json"));
        let value = if path.try_exists()? && !self.preview {
            serde_json::from_str::<Value>(&read(&path, MAX_CURSOR_BYTES)?)?
        } else {
            Value::Null
        };
        let tx = self.write_transaction()?;
        let seen: Option<i64> = tx
            .query_row("SELECT seq FROM cursors WHERE mode=?", [name], |r| r.get(0))
            .optional()?;
        let mut seq = seen.or_else(|| prior["seq"].as_i64()).unwrap_or_default();
        if !value.is_null() {
            seq = import(&tx, name, &value, seq, now)?;
        }
        advance(&tx, name, seq, now)?;
        tx.commit()?;
        Ok(())
    }
    fn bootstrap(&self, name: &str, now: i64) -> Result<()> {
        let path = self.dir.join(CURSOR);
        let prior: Value = if path.try_exists()? {
            serde_json::from_str(&read(&path, MAX_CURSOR_BYTES)?)?
        } else {
            Value::Null
        };
        if !prior.is_null() && !prior.is_object() {
            return Err(super::Error::Invalid(format!(
                "{}: expected a JSON object",
                path.display()
            )));
        }
        self.replay(name, &prior[name], now)
    }
    pub(super) fn seed(&self, name: &str, now: i64) -> Result<State> {
        let path = self.dir.join(format!("{name}.json"));
        if self.preview || !path.try_exists()? {
            return Ok(State::default());
        }
        let mut data: Value = serde_json::from_str(&read(&path, MAX_CURSOR_BYTES)?)?;
        if name != "prs" {
            self.bootstrap(name, now)?;
        }
        let saved: i64 = self
            .conn
            .query_row("SELECT seq FROM cursors WHERE mode=?", [name], |r| r.get(0))
            .optional()?
            .unwrap_or_default();
        let seq = last_seq(&data).max(saved);
        let mut state = State {
            seq,
            ..State::default()
        };
        if path
            .metadata()?
            .modified()?
            .elapsed()
            .is_ok_and(|age| age.as_secs() >= 86400)
        {
            return Ok(state);
        }
        seed::restore(name, &mut data, &mut state);
        Ok(state)
    }
}

fn last_seq(data: &Value) -> i64 {
    data["events"]
        .as_array()
        .and_then(|events| events.last())
        .and_then(|e| e["seq"].as_i64())
        .unwrap_or_default()
}
