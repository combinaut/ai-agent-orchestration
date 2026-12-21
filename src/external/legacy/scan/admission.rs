use super::{Duration, Error, Exec, Instant, Path, Result, Session, Value, fs, variable};
use rustix::time::{ClockId, clock_gettime};
use serde_json::json;
use std::{
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
    thread::sleep,
};
fn seconds(clock: ClockId) -> f64 {
    Duration::try_from(clock_gettime(clock))
        .unwrap_or_default()
        .as_secs_f64()
}
fn save(path: &Path, data: &Value) -> Result<()> {
    let tmp = tempfile::NamedTempFile::new_in(
        path.parent()
            .ok_or(Error::Invalid("missing state directory".into()))?,
    )?;
    serde_json::to_writer(tmp.as_file(), data)?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
fn lock(dir: &Path, deadline: Instant) -> Result<fs::File> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join("github.lock"))?;
    let limit = deadline.min(Instant::now() + Duration::from_secs(15));
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
            Err(fs::TryLockError::WouldBlock) if Instant::now() >= limit => {
                return Err(Error::Invalid(
                    "GitHub poll busy; read not attempted".into(),
                ));
            }
            Err(fs::TryLockError::WouldBlock) => sleep(Duration::from_millis(50)),
        }
    }
}
fn admit(path: &Path) -> Result<Value> {
    let mut state = if path.try_exists()? {
        serde_json::from_slice(&fs::read(path)?)?
    } else {
        json!({})
    };
    let delay = state["until"].as_f64().unwrap_or_default() - seconds(ClockId::Realtime);
    if delay > 0.0 && delay <= 3605.0 {
        return Err(Error::Invalid(format!(
            "GitHub poll cooldown; state {}; read not attempted",
            path.display()
        )));
    }
    let wait = spacing(&state);
    record(&mut state, wait)?;
    state["last_started"] = json!(seconds(ClockId::Realtime));
    state["last_monotonic"] = json!(seconds(ClockId::Monotonic));
    state["pending_start"] = json!(true);
    save(path, &state)?;
    Ok(state)
}
fn finish(state: &mut Value, result: &Result<Vec<u8>>) {
    state["pending_start"] = json!(false);
    let Err(e) = result else {
        state["until"] = json!(0);
        state["failures"] = json!(0);
        return;
    };
    let text = e.to_string().to_lowercase();
    if !["rate limit", "rate_limit", "http 429", "abuse detection"]
        .iter()
        .any(|s| text.contains(s))
    {
        return;
    }
    let n = state["failures"].as_u64().unwrap_or_default().min(6);
    let delay = (60u32 << n).min(3600);
    state["until"] = json!(seconds(ClockId::Realtime) + f64::from(delay) + 5.);
    state["failures"] = json!(n + 1);
    let limited = &mut state["callers"]["audit.py"]["limited"];
    *limited = json!(limited.as_u64().unwrap_or_default().saturating_add(1));
}
impl Session {
    pub(super) fn gh(&self, args: &[&str]) -> Result<String> {
        let dir = variable("GITHUB_POLL_STATE_DIR")
            .map(PathBuf::from)
            .or_else(|| variable("HOME").map(|s| PathBuf::from(s).join(".cache/orch-github-poll")))
            .ok_or(Error::Invalid("cannot resolve home directory".into()))?;
        let path = dir.join("github.json");
        let _lock = lock(&dir, self.0)?;
        let mut state = admit(&path)?;
        let result = self.run(Exec::cmd("gh").args(args), vec![], 30);
        finish(&mut state, &result);
        save(&path, &state)?;
        String::from_utf8(result?).map_err(|e| Error::Invalid(e.to_string()))
    }
}
#[test]
fn cooldown_refuses_before_launch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("github.json");
    save(&path, &json!({"until":seconds(ClockId::Realtime)+60.})).unwrap();
    assert!(admit(&path).unwrap_err().to_string().contains("cooldown"));
    let _held = lock(dir.path(), Instant::now()).unwrap();
    assert!(lock(dir.path(), Instant::now()).is_err());
}

fn spacing(state: &Value) -> f64 {
    let elapsed = seconds(ClockId::Monotonic) - state["last_monotonic"].as_f64().unwrap_or(-3.0);
    if state["pending_start"] == true {
        3.0
    } else {
        (3.0 - elapsed).clamp(0.0, 3.0)
    }
}

fn record(state: &mut Value, wait: f64) -> Result<()> {
    let invalid = || Error::Invalid("invalid GitHub poll state".into());
    let callers = state
        .as_object_mut()
        .ok_or_else(invalid)?
        .entry("callers")
        .or_insert(json!({}));
    let counter = callers
        .as_object_mut()
        .ok_or_else(invalid)?
        .entry("audit.py")
        .or_insert(json!({"started":0,"limited":0}));
    let count = counter["started"]
        .as_u64()
        .and_then(|n| n.checked_add(1))
        .ok_or_else(invalid)?;
    sleep(Duration::from_secs_f64(wait));
    counter["started"] = json!(count);
    counter["last_started"] = json!(seconds(ClockId::Realtime));
    Ok(())
}
