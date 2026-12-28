use super::{Cleanup, Context, Finding, Result, files, fingerprint, records};
use crate::{
    domain::slots::ProcessId,
    external::{machine::started_ms, watch},
};
use rustix::process::test_kill_process;
use std::{fs, io, path::Path};

fn valid_mark(mark: &super::Value) -> bool {
    mark.is_number() || mark.as_str().is_some_and(|s| !s.trim().is_empty())
}
fn reused_pid(pid: rustix::process::Pid, mark: &super::Value) -> bool {
    let Some(saved) = mark.as_u64().filter(|ms| *ms >= 1_000_000_000_000) else {
        return false;
    };
    ProcessId::new(pid.as_raw_nonzero().get().unsigned_abs())
        .and_then(started_ms)
        .is_some_and(|started| started > saved)
}
fn dead(home: &Path, path: &Path) -> Option<String> {
    let binding = records::record(path)?;
    if binding["runtime"] == "codex" {
        return None;
    }
    let id = binding["pid"].as_i64()?.to_string();
    let pid = records::pid(&id)?;
    let mark = &binding["proc_start"];
    if !valid_mark(mark) {
        return None;
    }
    let fingerprint = fingerprint(&serde_json::to_vec(&binding).ok()?);
    match test_kill_process(pid) {
        Err(rustix::io::Errno::SRCH) => Some(fingerprint),
        Ok(()) => {
            let session = match records::session(home, &id) {
                Ok(session) => session,
                Err(super::super::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                    return reused_pid(pid, mark).then_some(fingerprint);
                }
                Err(_) => return None,
            };
            let live = crate::external::claude_session::process_mark(&session)?;
            (valid_mark(live) && live != mark).then_some(fingerprint)
        }
        Err(_) => None,
    }
}

impl Context {
    pub(super) fn bindings(&self) -> Result<Finding> {
        let mut finding = Finding::default();
        for path in files(&self.state.join("bindings"))? {
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| watch::bind::recipient(s, None))
                .filter(|_| records::binding(&self.home, &path).is_none())
            else {
                continue;
            };
            if let Some(fingerprint) = dead(&self.home, &path) {
                finding.cleanup.push(Cleanup::Retire {
                    name: name.into(),
                    fingerprint,
                });
            } else {
                finding.needs_you.push(format!(
                    "The session for {} may have ended. If it is gone, move the file to bindings/retired. Otherwise, rebind it from the active session.",
                    path.display()
                ));
            }
        }
        let count = finding.cleanup.len() + finding.needs_you.len();
        if count == 0 {
            return Ok(Finding::good("No stale native peer bindings."));
        }
        finding.message = format!(
            "{count} stale or invalid bindings. {} ready to retire. {}",
            finding.cleanup.len(),
            finding.needs_you.join(" ")
        );
        finding.message.truncate(finding.message.trim_end().len());
        Ok(finding)
    }
}

pub(in crate::external::doctor) fn retire(
    dir: &Path,
    name: &str,
    expected: &str,
) -> io::Result<()> {
    let paths = crate::paths::Paths::from_env().map_err(io::Error::other)?;
    retire_in(paths.claude.home(), dir, name, expected)
}
fn retire_in(home: &Path, dir: &Path, name: &str, expected: &str) -> io::Result<()> {
    if !watch::bind::recipient(name, None) {
        return Err(io::Error::other("invalid binding name"));
    }
    let _lock = watch::lock(dir, ".binding").map_err(io::Error::other)?;
    let archive = dir.join("retired");
    fs::create_dir_all(&archive)?;
    if archive.is_symlink() {
        return Err(io::Error::other("invalid retired directory"));
    }
    let target = tempfile::Builder::new()
        .prefix("binding-")
        .tempdir_in(archive)?;
    let path = dir.join(name);
    if dead(home, &path).as_deref() != Some(expected) {
        return Err(io::Error::other("binding changed or process is live"));
    }
    fs::rename(path, target.path().join(name))?;
    println!("Retired {name} to {}", target.keep().display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn write(path: &Path, pid: u32, mark: u64) {
        let data = serde_json::json!({"pid":pid,"proc_start":mark,"session_id":"test","socket":format!("/tmp/cc-socks/{pid}.sock"),"token":"test"});
        fs::write(path, data.to_string()).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    #[test]
    fn retire_only_the_confirmed_dead_process() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let name = "architect-demo.json";
        let path = dir.join(name);
        write(&path, i32::MAX as u32, 1);
        let expected = dead(dir, &path).unwrap();
        write(&path, i32::MAX as u32, 2);
        assert!(retire_in(dir, dir, name, &expected).is_err());
        write(&path, std::process::id(), 1);
        assert!(retire_in(dir, dir, name, &expected).is_err());
        assert!(path.is_file());
        write(&path, i32::MAX as u32, 1);
        let original = fs::read(&path).unwrap();
        retire_in(dir, dir, name, &expected).unwrap();
        assert!(!path.exists());
        let saved = fs::read_dir(dir.join("retired"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(saved.path().join(name)).unwrap(), original);
    }

    #[test]
    fn reused_pid_requires_distinct_readable_marks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("coordinator.json");
        let pid = std::process::id();
        write(&path, pid, 1);
        let sessions = root.join(".claude/sessions");
        fs::create_dir_all(&sessions).unwrap();
        let session = sessions.join(format!("{pid}.json"));
        for data in ["{}", "invalid", r#"{"procStart":1}"#, r#"{"procStart":""}"#] {
            fs::write(&session, data).unwrap();
            assert!(dead(root, &path).is_none());
        }
        fs::write(&session, r#"{"procStart":2}"#).unwrap();
        let expected = dead(root, &path).unwrap();
        fs::write(&session, r#"{"procStart":1}"#).unwrap();
        assert!(retire_in(root, root, "coordinator.json", &expected).is_err());
        fs::write(&session, r#"{"procStart":2}"#).unwrap();
        retire_in(root, root, "coordinator.json", &expected).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn older_mark_requires_a_missing_session_for_pid_reuse() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("coordinator.json");
        let pid = std::process::id();
        let started = started_ms(ProcessId::new(pid).unwrap()).unwrap();
        write(&path, pid, started);
        assert!(dead(root, &path).is_none());
        let mark = started.checked_sub(60_000).unwrap();
        write(&path, pid, mark);
        let session = root.join(format!(".claude/sessions/{pid}.json"));
        fs::create_dir_all(root.join(".claude/sessions")).unwrap();
        let data = serde_json::json!({"sessionId":"test","startedAt":mark,"messagingSocketPath":format!("/tmp/cc-socks/{pid}.sock")});
        fs::write(&session, data.to_string()).unwrap();
        assert!(records::binding(root, &path).is_some());
        assert!(dead(root, &path).is_none());
        fs::write(&session, "{").unwrap();
        assert!(dead(root, &path).is_none());
        fs::remove_file(session).unwrap();
        let expected = dead(root, &path).unwrap();
        retire_in(root, root, "coordinator.json", &expected).unwrap();
        assert!(!path.exists());
    }
}
