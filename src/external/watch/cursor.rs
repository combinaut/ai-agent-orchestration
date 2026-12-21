use super::{
    Alert, Mode, OptionalExtension, Result, State, Store, Value, atomic, json, params, queue, read,
};
use rusqlite::Transaction;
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
        let path = self.dir.join(if self.preview {
            "preview.cursor"
        } else {
            CURSOR
        });
        let mut data = if path.try_exists()? {
            serde_json::from_str::<Value>(&read(&path, 8 * 1024 * 1024)?)?
        } else {
            json!({})
        };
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
                continue;
            }
            let name = mode.name();
            if let Err(e) = self.replay(name, &data[name], now) {
                eprintln!("watch: reading {name}: {e}");
                continue;
            }
            self.heartbeat(name, now)?;
            let (seq,since,stale):(i64,i64,bool)=self.conn.query_row("SELECT seq,since,coalesce(stale,0) FROM cursors LEFT JOIN health USING(mode) WHERE mode=?",[name],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            data[name] = json!({"seq":seq,"since":since,"stale":stale});
        }
        atomic(&path, &serde_json::to_vec(&data)?)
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
            serde_json::from_str::<Value>(&read(&path, 8 * 1024 * 1024)?)?
        } else {
            Value::Null
        };
        let tx = self.conn.unchecked_transaction()?;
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
    pub(super) fn seed(&self, name: &str) -> Result<State> {
        let path = self.dir.join(format!("{name}.json"));
        if self.preview || !path.try_exists()? {
            return Ok(State::default());
        }
        let mut data: Value = serde_json::from_str(&read(&path, 8 * 1024 * 1024)?)?;
        let seq = data["events"]
            .as_array()
            .and_then(|events| events.last())
            .and_then(|e| e["seq"].as_i64())
            .unwrap_or_default();
        let mut state = State {
            seq,
            ..State::default()
        };
        match name {
            "prs" | "audit" | "pulls" => state.before = data["before"].take(),
            "context" | "hog" => {
                state.active = serde_json::from_value(data["before"].take()).unwrap_or_default();
            }
            _ => {}
        }
        if name == "pulls" && !state.before.is_null() {
            state.since.insert("baseline".into(), 1);
        }
        Ok(state)
    }
}
fn import(tx: &Transaction<'_>, name: &str, raw: &Value, seen: i64, now: i64) -> Result<i64> {
    let mut seq = seen;
    for event in raw["events"].as_array().into_iter().flatten() {
        let Some(n) = event["seq"].as_i64().filter(|n| *n > seq) else {
            continue;
        };
        let row: Value = serde_json::from_str(event["line"].as_str().unwrap_or("{}"))?;
        let at = event["at"]
            .as_f64()
            .and_then(|n| std::time::Duration::try_from_secs_f64(n).ok())
            .and_then(|v| i64::try_from(v.as_secs()).ok())
            .unwrap_or(now)
            .min(now);
        seq = n;
        if at <= now - 3600 {
            continue;
        }
        let alerts = row["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|s| parse(name, s))
            .collect::<Vec<_>>();
        queue::enqueue(tx, name, &alerts, at)?;
    }
    Ok(seq)
}
fn parse(name: &str, s: &str) -> Alert {
    if s.ends_with(" cleared") || s.starts_with("CLEARED ") || s.contains(" RECOVERED") {
        return Alert::clear(s);
    }
    let mut a = Alert::start(s);
    if matches!(name, "workers" | "context" | "pulls" | "todo") && !s.starts_with("WORKER WAITING ")
    {
        a.owner = s
            .split_whitespace()
            .take(5)
            .find_map(|word| word.strip_prefix("owner="))
            .filter(|id| *id != "?")
            .map(str::to_owned);
    }
    a
}
