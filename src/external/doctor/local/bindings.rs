use super::{Cleanup, Context, Finding, Result, files, fingerprint, records};
use crate::external::watch;
use rustix::process::test_kill_process;
use std::{fs, io, path::Path};

fn recipient(name: &str) -> bool {
    name == "coordinator.json"
        || name
            .strip_prefix("architect-")
            .and_then(|s| s.strip_suffix(".json"))
            .is_some_and(|id| !id.is_empty() && watch::owner_chars(id))
}

fn dead(path: &Path) -> Option<String> {
    let binding = records::record(path)?;
    if binding["runtime"] == "codex" {
        return None;
    }
    let pid = records::pid(&binding["pid"].as_i64()?.to_string())?;
    let mark = &binding["proc_start"];
    if !(mark.is_number() || mark.as_str().is_some_and(|s| !s.is_empty()))
        || test_kill_process(pid) != Err(rustix::io::Errno::SRCH)
    {
        return None;
    }
    Some(fingerprint(&serde_json::to_vec(&binding).ok()?))
}

impl Context {
    pub(super) fn bindings(&self) -> Result<Finding> {
        let mut finding = Finding::default();
        for path in files(&self.state.join("bindings"))? {
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| recipient(s))
            else {
                continue;
            };
            if records::binding(&self.home, &path).is_some() {
                continue;
            }
            if let Some(fingerprint) = dead(&path) {
                finding.cleanup.push(Cleanup::Retire {
                    name: name.into(),
                    fingerprint,
                });
            } else {
                finding.needs_you.push(format!("In the owning session run orch bind-self --output ~/.claude/coordinator/watchers/bindings/{name}"));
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
    if !recipient(name) {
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
    if dead(&path).as_deref() != Some(expected) {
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

    fn write(path: &Path, pid: u32, mark: u32) {
        let data = serde_json::json!({"pid":pid,"proc_start":mark,"session_id":"test","socket":"/tmp/test.sock","token":"test"});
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
        let expected = dead(&path).unwrap();
        write(&path, i32::MAX as u32, 2);
        assert!(retire(dir, name, &expected).is_err());
        write(&path, std::process::id(), 1);
        assert!(retire(dir, name, &expected).is_err());
        assert!(path.is_file());
        write(&path, i32::MAX as u32, 1);
        let original = fs::read(&path).unwrap();
        retire(dir, name, &expected).unwrap();
        assert!(!path.exists());
        let saved = fs::read_dir(dir.join("retired"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(saved.path().join(name)).unwrap(), original);
    }
}
