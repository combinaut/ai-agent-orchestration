use super::{Context, Finding, MetadataExt, Path, Result, Value, files, read};
use crate::external::claude_session::process_mark;
use rustix::process::{Pid, getuid, test_kill_process, test_kill_process_group};

fn pid(raw: &str) -> Option<Pid> {
    if raw.starts_with('0') || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Pid::from_raw(raw.parse().ok()?)
}
fn stale(path: &Path) -> bool {
    if path
        .file_name()
        .is_none_or(|s| s.as_encoded_bytes().starts_with(b"."))
        || !path.is_file()
    {
        return false;
    }
    let Ok(text) = read(path) else { return false };
    if text.contains('\0') {
        return false;
    }
    let mut fields = text.split_whitespace();
    let process = fields.next().and_then(pid);
    let mut group = fields.next().map_or(process, pid);
    if fields.next().is_some() {
        group = None;
    }
    let gone = Err(rustix::io::Errno::SRCH);
    !process.is_some_and(|p| test_kill_process(p) != gone)
        && !group.is_some_and(|p| test_kill_process_group(p) != gone)
}
impl Context {
    pub(super) fn slots() -> Result<Finding> {
        let dir = match crate::external::files::slot_settings::load() {
            Ok((settings, _)) => settings.dir,
            Err(err) => return Ok(Finding::bad(err.to_string())),
        };
        let count = files(&dir)?.iter().filter(|p| stale(p)).count();
        if count > 0 {
            let noun = if count == 1 { "record" } else { "records" };
            return Ok(Finding::bad(format!(
                "{count} stale {noun}. Inspect heavy-slot list before clearing them."
            )));
        }
        Ok(Finding::good("No stale heavy-slot records."))
    }
    pub(super) fn bindings(&self) -> Result<Finding> {
        let count = files(&self.state.join("bindings"))?
            .iter()
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name == "coordinator.json"
                    || name.starts_with("architect-") && name.ends_with(".json")
            })
            .filter(|p| binding(&self.home, p).is_none())
            .count();
        if count > 0 {
            return Ok(Finding::bad(format!(
                "{count} stale or invalid bindings. Ask their owners to rebind."
            )));
        }
        Ok(Finding::good("No stale native peer bindings."))
    }
}
pub(crate) fn binding(home: &Path, path: &Path) -> Option<Value> {
    let info = path.symlink_metadata().ok()?;
    let uid = getuid().as_raw();
    if !info.is_file() || info.uid() != uid || info.mode() & 0o7777 != 0o600 {
        return None;
    }
    let v: Value = serde_json::from_str(&read(path).ok()?).ok()?;
    let id = v["pid"].as_i64()?.to_string();
    let socket = v["socket"].as_str()?;
    if socket != format!("/tmp/cc-socks/{id}.sock")
        && socket != format!("/tmp/cc-socks-{uid}/{id}.sock")
    {
        return None;
    }
    test_kill_process(pid(&id)?).ok()?;
    let file = home.join(format!(".claude/sessions/{id}.json"));
    let session: Value = serde_json::from_str(&read(&file).ok()?).ok()?;
    (!v["session_id"].as_str()?.is_empty()
        && !v["token"].as_str()?.is_empty()
        && v["session_id"] == session["sessionId"]
        && v.get("proc_start")? == process_mark(&session)?
        && v["socket"] == session["messagingSocketPath"])
        .then_some(v)
}

use super::Exec;
impl Context {
    pub(super) fn worktrees(&self) -> Result<Finding> {
        let saved = self.state.join("open-work/open-work.json");
        let data: Value = read(&saved)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut seen = std::collections::BTreeSet::new();
        let clones = data["clones"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str);
        let mut stale = vec![];
        let install = self.clone.to_string_lossy();
        for path in std::iter::once(install.as_ref())
            .chain(clones)
            .filter(|p| seen.insert(*p))
        {
            let count = self.prunable(path)?;
            if count > 0 {
                stale.push(format!("{} ({count} prunable)", Value::from(path)));
            }
        }
        if stale.is_empty() {
            return Ok(Finding::good(
                "No prunable worktree records in the install or known workspace clones.",
            ));
        }
        Ok(Finding::bad(format!(
            "Inspect git worktree prune --dry-run in {}.",
            stale.join(", ")
        )))
    }
    fn prunable(&self, path: &str) -> Result<usize> {
        let listing =
            self.run(Exec::cmd("git").args(["-C", path, "worktree", "list", "--porcelain", "-z"]))?;
        let count = listing
            .split('\0')
            .filter(|s| *s == "prunable" || s.starts_with("prunable "))
            .count();
        Ok(count)
    }
}
