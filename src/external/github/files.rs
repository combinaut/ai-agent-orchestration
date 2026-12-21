use super::{Client, Error, Result, Time, cooldown, now};
use serde_json::{Value, json};
use std::{
    fs::{self, File, TryLockError},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    process,
};
const LIMIT: u64 = 2 * 1024 * 1024;

pub(super) fn read(path: &Path) -> Result<Value> {
    let file = match File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(json!({})),
        other => other?,
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(Error::Message("oversized GitHub state".into()));
    }
    Ok(serde_json::from_slice(&bytes)?)
}
pub(super) fn save(path: &Path, data: &Value) -> Result<()> {
    persist(path, data)
        .map_err(|e| Error::Message(format!("GitHub poll state {}: {e}", path.display())))
}
fn persist(path: &Path, data: &Value) -> io::Result<()> {
    let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    serde_json::to_writer(tmp.as_file(), data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
pub(super) fn record(path: &Path) -> Result<()> {
    persist(path, &json!({"pid":process::id(),"since":now().wall}))
        .map_err(|e| Error::Message(format!("GitHub poll holder {}: {e}", path.display())))
}
fn holder(path: &Path) -> String {
    let data = read(path).unwrap_or_default();
    let (Some(pid), Some(since)) = (data["pid"].as_u64(), data["since"].as_f64()) else {
        return "holder pid=unknown age=unknown".into();
    };
    let age = (now().wall - since).max(0.);
    let stuck = if age > 60. { " stuck" } else { "" };
    format!("holder pid={pid} age={age:.1}s{stuck}")
}
impl Client {
    pub(super) fn cooling(&self) -> Error {
        Error::Admission(format!(
            "GitHub poll cooldown; state {}; read not attempted",
            self.path.display()
        ))
    }
    pub(super) fn busy(&self, admitted: bool) -> Error {
        let reason = if admitted {
            "admission deadline exhausted"
        } else {
            "read not attempted"
        };
        Error::Admission(format!(
            "GitHub poll busy; {}; {reason}",
            holder(&self.dir.join("holder.json"))
        ))
    }
    pub(super) fn delay(&self) -> f64 {
        read(&self.path).map_or(0., |data| cooldown(&data, now().wall))
    }
    fn open(&self, write: bool) -> io::Result<File> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.dir)?;
        let name = if write {
            "github-write.lock"
        } else {
            "github.lock"
        };
        File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(self.dir.join(name))
    }
    pub(super) fn lock(&self, deadline: Time, write: bool) -> Result<File> {
        let start = now();
        let end = if write {
            deadline
        } else {
            start.after((deadline.left(start) - 0.25).clamp(0., 15.))
        };
        let file = self.open(write).map_err(|e| {
            Error::Message(format!("GitHub poll state {}: {e}", self.dir.display()))
        })?;
        loop {
            self.check(deadline)?;
            if !write && self.delay() > 0. {
                return Err(self.cooling());
            }
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::Error(e)) => return Err(e.into()),
                Err(TryLockError::WouldBlock) => (),
            }
            let left = end.left(now());
            if left <= 0. {
                return Err(self.wait_error(write));
            }
            if let Err(error) = self.pause(left.min(0.05), deadline) {
                return Err(self.wait_failure(error, write));
            }
        }
    }
    fn wait_failure(&self, error: Error, write: bool) -> Error {
        match error {
            Error::Deadline(_) => self.wait_error(write),
            _ => error,
        }
    }
    fn wait_error(&self, write: bool) -> Error {
        if !write {
            return self.busy(false);
        }
        Error::Message(format!(
            "GitHub write timeout waiting for another retry; {}",
            holder(&self.dir.join("github-write-holder.json"))
        ))
    }
}
