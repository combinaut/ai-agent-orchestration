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
mod tests {
    mod process_marks;

    use super::*;

    #[test]
    fn coordinator_signal_kinds() {
        for kind in [
            "RECYCLE-WORKER",
            "RECYCLE-WORKER-SOFT",
            "RECYCLE-WORKER-HARD",
            "WORKER IDLE",
            "WORKER DONE",
            "WORKER QUESTION",
            "WORKER ANSWER",
            "TODO ANSWER",
        ] {
            assert!(fallback(&format!("{kind} p1 owner=w1")));
        }
        assert!(!fallback("CLOSED a/b#1 owner=w1 WORKER DONE p1"));
        assert!(!fallback("WORKER WAITING p1 owner=w1"));
    }
}
