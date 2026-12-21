mod ask;
mod questions;
use super::{Error, Exec, Result, Value, env, io, read};
use crate::domain::agents::signals::{self, Update};
pub(crate) use ask::Ask;
use std::{
    fmt::Write as _,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use tempfile::NamedTempFile;

pub(crate) struct Store {
    pub(crate) dir: PathBuf,
    pub(crate) panel: PathBuf,
}

fn now() -> f64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs_f64()
}

fn nonce() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| Error::Message(e.to_string()))?;
    bytes[6] = bytes[6] & 15 | 64;
    bytes[8] = bytes[8] & 63 | 128;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

fn writing(root: &Path, err: io::Error) -> Error {
    match err.kind() {
        io::ErrorKind::TimedOut => Error::Io(err),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            Error::Denied(root.into())
        }
        _ => Error::Message(format!("{}: {err}", root.display())),
    }
}
fn load(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Message(format!("{}: {e}", path.display()))),
    }
}
fn json(path: &Path) -> Result<Value> {
    Ok(load(path)?
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default())
}

fn digest(pane: &str) -> Result<String> {
    let data = read(
        Exec::cmd("/usr/bin/openssl")
            .args(["dgst", "-sha256", "-binary"])
            .stdin(pane.to_owned()),
        None,
    )?;
    if data.len() != 32 {
        return Err(Error::Invalid("invalid pane digest"));
    }

    let mut hex = String::with_capacity(64);
    for byte in data {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

impl Store {
    fn lock(&self, wait: Option<(&Ask, bool)>) -> Result<Option<File>> {
        if env::var_os("ORCH_ANSWERS_LOCK_HELD").is_some_and(|v| !v.is_empty()) {
            return Ok(None);
        }
        let denied = |e| writing(&self.panel, e);
        fs::create_dir_all(&self.panel).map_err(denied)?;
        let file = File::options()
            .create(true)
            .append(true)
            .open(self.panel.join(".answers.lock"))
            .map_err(denied)?;
        if let Some((ask, creating)) = wait {
            try_lock(&file, ask, creating).map_err(denied)?;
        } else {
            file.lock().map_err(denied)?;
        }
        Ok(Some(file))
    }

    fn save(&self, path: &Path, text: &str) -> Result<()> {
        let denied = |e| writing(&self.dir, e);
        fs::create_dir_all(&self.dir).map_err(denied)?;
        let mut temp = NamedTempFile::new_in(&self.dir).map_err(denied)?;
        temp.write_all(text.as_bytes()).map_err(denied)?;
        temp.persist(path).map_err(|e| denied(e.error))?;
        Ok(())
    }

    pub(crate) fn record(&self, id: Value, fields: &Value, new_job: bool) -> Result<()> {
        let pane = signals::worker(&id)?;
        let path = self.dir.join(format!("pane-{}.json", digest(pane)?));
        let _lock = self.lock(None)?;
        match signals::record(id, &json(&path)?, fields, new_job, now(), &nonce()?) {
            Update::Keep => (),
            Update::Duplicate => eprintln!("orch-signal: done unchanged; no new completion"),
            Update::Save(value) => self.save(&path, &value.to_string())?,
        }
        Ok(())
    }
}

fn try_lock(file: &File, ask: &Ask, creating: bool) -> io::Result<()> {
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(fs::TryLockError::Error(e)) => return Err(e),
            Err(fs::TryLockError::WouldBlock) => (),
        }
        if creating && ask.cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let left = ask.deadline().saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
}
