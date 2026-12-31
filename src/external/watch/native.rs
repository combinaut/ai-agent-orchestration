use super::{Duration, Error, Path, Result, Value, fs, read};
use crate::external::claude_session::process_mark;
use crate::paths::Paths;
use rustix::process::{Pid, getuid, test_kill_process};
use std::{
    net::Shutdown,
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
};

use subprocess::{Exec, Redirection};
fn invalid() -> Error {
    Error::Invalid("invalid or stale peer binding".into())
}
fn fallback(text: &str) -> bool {
    [
        "RECYCLE-WORKER ",
        "RECYCLE-WORKER-SOFT ",
        "RECYCLE-WORKER-HARD ",
        "WORKER IDLE ",
        "WORKER REVIEW ",
        "WORKER DONE ",
        "WORKER QUESTION ",
        "WORKER ANSWER ",
        "TODO ANSWER ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
}

pub(crate) fn send(paths: &Paths, alert: &super::Alert, text: &str) -> Result<()> {
    let dir = paths.claude.root().join("coordinator/watchers/bindings");
    let coordinator = dir.join("coordinator.json");
    let Some(owner) = &alert.owner else {
        return bound(paths, &coordinator, text);
    };
    if !super::owner_chars(owner) {
        return Err(invalid());
    }
    let path = dir.join(format!("architect-{owner}.json"));
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if fallback(&alert.text) {
                return bound(paths, &coordinator, text);
            }
            Ok(())
        }
        _ => bound(paths, &path, text),
    }
}

fn bound(paths: &Paths, path: &Path, text: &str) -> Result<()> {
    deliver(paths, path, text, None)
}

pub(crate) fn architect_binding(base: &Path, owner: &str) -> Result<std::path::PathBuf> {
    if owner.is_empty() || !super::owner_chars(owner) {
        return Err(invalid());
    }
    Ok(base.join(format!("watchers/bindings/architect-{owner}.json")))
}

pub(crate) fn send_architect(paths: &Paths, owner: &str, text: &str) -> Result<()> {
    let base = paths.claude.root().join("coordinator");
    bound(paths, &architect_binding(&base, owner)?, text)
}

pub(crate) fn ready(paths: &Paths, id: &str) -> bool {
    let path = paths
        .claude
        .root()
        .join("coordinator/watchers/bindings/coordinator.json");
    let Ok(data) = read(&path, 65536) else {
        return false;
    };
    let Ok(binding) = serde_json::from_str::<Value>(&data) else {
        return false;
    };
    if binding["session_id"] != id {
        return false;
    }
    let Some(pid) = binding["pid"].as_u64() else {
        return false;
    };
    if i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .is_none_or(|pid| test_kill_process(pid).is_err())
    {
        return false;
    }
    let record = paths.claude.sessions().join(format!("{pid}.json"));
    let Ok(data) = read(&record, 65536) else {
        return false;
    };
    let Ok(live) = serde_json::from_str::<Value>(&data) else {
        return false;
    };
    live["sessionId"] == id && process_mark(&live) == Some(&binding["proc_start"])
}

pub(crate) fn resume(paths: &Paths, id: &str) -> Result<()> {
    let path = paths
        .claude
        .root()
        .join("coordinator/watchers/bindings/coordinator.json");
    deliver(
        paths,
        &path,
        "Herdr restarted. Re-arm your Coordinator feed, check your binding and verify native delivery with the restored architects.",
        Some(id),
    )
}

fn deliver(paths: &Paths, path: &Path, text: &str, expected: Option<&str>) -> Result<()> {
    let info = path.symlink_metadata().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound && path.ends_with("coordinator.json") {
            return Error::UnboundCoordinator;
        }
        Error::Io(e)
    })?;
    if !info.is_file() || info.uid() != getuid().as_raw() || info.mode() & 0o7777 != 0o600 {
        return Err(invalid());
    }
    let data: Value = serde_json::from_str(&read(path, 65536)?)?;
    if expected.is_some_and(|id| data["session_id"] != id || data["runtime"] == "codex") {
        return Err(invalid());
    }
    if data["runtime"] == "codex" {
        return codex(&data, text);
    }
    claude(&paths.claude.sessions(), &data, text)
}
pub(super) fn codex(data: &Value, text: &str) -> Result<()> {
    let session = data["session_id"].as_str().ok_or_else(invalid)?;
    uuid::Uuid::parse_str(session).map_err(|_| invalid())?;
    let job = Exec::cmd("codex")
        .args(["queue", "--thread", session, "--message", text])
        .stdin(Redirection::Null)
        .stdout(Redirection::Null)
        .start()?;
    let Some(status) = job.wait_timeout(Duration::from_secs(5))? else {
        let _ = job.kill();
        return Err(Error::Invalid("codex queue timeout".into()));
    };
    if !status.success() {
        return Err(Error::Invalid(format!("codex queue: {status}")));
    }
    Ok(())
}
fn claude(sessions: &Path, b: &Value, text: &str) -> Result<()> {
    let pid = b["pid"]
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .filter(|n| *n > 0)
        .ok_or_else(invalid)?;
    test_kill_process(Pid::from_raw(pid).ok_or_else(invalid)?).map_err(|_| invalid())?;
    let path = sessions.join(format!("{pid}.json"));
    let session: Value = serde_json::from_str(&read(&path, 65536)?)?;
    if b["session_id"].as_str().is_none_or(str::is_empty)
        || b["session_id"] != session["sessionId"]
        || !process_mark(&session).is_some_and(|mark| *mark == b["proc_start"])
        || b["socket"] != session["messagingSocketPath"]
    {
        return Err(invalid());
    }
    let token = b["token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    let socket = b["socket"].as_str().ok_or_else(invalid)?;
    connect(Path::new(socket), pid, token, text)
}
fn connect(path: &Path, pid: i32, token: &str, text: &str) -> Result<()> {
    let uid = getuid().as_raw();
    if path != Path::new(&format!("/tmp/cc-socks/{pid}.sock"))
        && path != Path::new(&format!("/tmp/cc-socks-{uid}/{pid}.sock"))
    {
        return Err(invalid());
    }
    let info = fs::symlink_metadata(path)?;
    if !info.file_type().is_socket() || info.uid() != uid {
        return Err(invalid());
    }
    let stream = UnixStream::connect(path)?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    crate::external::native_message::write(&stream, token, text)?;
    stream.shutdown(Shutdown::Write)?;
    Ok(())
}

#[cfg(test)]
mod tests;
