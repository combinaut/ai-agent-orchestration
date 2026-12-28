use super::{Context, Finding, MetadataExt, Path, Result, Value, read};
use crate::external::claude_session::process_mark;
use rustix::process::{Pid, getuid, test_kill_process};

pub(super) fn pid(raw: &str) -> Option<Pid> {
    if raw.starts_with('0') || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Pid::from_raw(raw.parse().ok()?)
}
use crate::{
    domain::slots::{Entry, Slots},
    external::{
        files::{SlotFolder, slot_settings},
        machine::Machine,
    },
};

pub(in crate::external::doctor) fn prune_slots() -> std::io::Result<()> {
    let (settings, _) = slot_settings::load().map_err(std::io::Error::other)?;
    let slots = Slots {
        files: &SlotFolder::new(settings.dir.clone()),
        processes: &Machine,
        clock: &Machine,
        settings: &settings,
    };
    slots.count().map_err(std::io::Error::other)?;
    Ok(())
}

impl Context {
    pub(super) fn slots() -> Result<Finding> {
        let (settings, _) = match slot_settings::load() {
            Ok(value) => value,
            Err(err) => return Ok(Finding::bad(err.to_string())),
        };
        let folder_path = settings.dir;
        let folder = SlotFolder::new(folder_path.clone());
        let mut finding = Finding::default();
        let mut count = 0;
        for file in folder.entries().map_err(std::io::Error::other)? {
            if file.entry.is_live(&Machine) {
                continue;
            }
            count += 1;
            if matches!(file.entry, Entry::Readable {record, is_link:false} if record.has_valid_ids())
            {
                finding.cleanup = vec![super::Cleanup::Slots];
            } else {
                finding.needs_you.push(format!(
                    "Check that no job owns {}. If unused, remove the invalid slot file.",
                    folder_path.join(&file.name).display()
                ));
            }
        }
        if count == 0 {
            return Ok(Finding::good("No stale heavy-slot records."));
        }
        let noun = if count == 1 { "record" } else { "records" };
        let mut steps = finding.needs_you.clone();
        if !finding.cleanup.is_empty() {
            steps.push("Use Fix all to free the dead slots.".into());
        }
        finding.message = format!("{count} stale {noun}. {}", steps.join(" "));
        Ok(finding)
    }
}
pub(super) fn record(path: &Path) -> Option<Value> {
    let info = path.symlink_metadata().ok()?;
    let uid = getuid().as_raw();
    if !info.is_file() || info.uid() != uid || info.mode() & 0o7777 != 0o600 {
        return None;
    }
    if info.len() > 65536 {
        return None;
    }
    serde_json::from_str(&read(path).ok()?).ok()
}
pub(crate) fn binding(home: &Path, path: &Path) -> Option<Value> {
    let v = record(path)?;
    let uid = getuid().as_raw();
    let id = v["pid"].as_i64()?.to_string();
    let socket = v["socket"].as_str()?;
    if socket != format!("/tmp/cc-socks/{id}.sock")
        && socket != format!("/tmp/cc-socks-{uid}/{id}.sock")
    {
        return None;
    }
    test_kill_process(pid(&id)?).ok()?;
    let session = session(home, &id).ok()?;
    (!v["session_id"].as_str()?.is_empty()
        && !v["token"].as_str()?.is_empty()
        && v["session_id"] == session["sessionId"]
        && v.get("proc_start")? == process_mark(&session)?
        && v["socket"] == session["messagingSocketPath"])
        .then_some(v)
}

pub(super) fn session(home: &Path, id: &str) -> Result<Value> {
    let file = home.join(format!(".claude/sessions/{id}.json"));
    Ok(serde_json::from_str(&read(&file)?)?)
}
