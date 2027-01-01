use super::{Error, Path, Result, Value, atomic, json, read};
use crate::external::claude_session::process_mark;
use crate::paths::Paths;
use std::{env, os::unix::fs::MetadataExt};

fn invalid() -> Error {
    Error::Invalid("invalid binding path or messaging environment".into())
}

fn invalid_record(field: &str) -> Error {
    Error::Invalid(format!(
        "Claude session record has missing or invalid {field}"
    ))
}

pub(crate) fn recipient(name: &str, workspace: Option<&str>) -> bool {
    if name == "coordinator.json" {
        return true;
    }
    let Some(id) = name
        .strip_prefix("architect-")
        .and_then(|s| s.strip_suffix(".json"))
    else {
        return false;
    };
    !id.is_empty() && super::owner_chars(id) && workspace.is_none_or(|w| w.is_empty() || w == id)
}

fn required(name: &str) -> Result<String> {
    env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)
}
pub(crate) fn bind(output: &Path) -> Result<()> {
    let paths = Paths::from_env().map_err(|_| invalid())?;
    let root = paths.claude.root();
    let dir = root.join("coordinator/watchers/bindings");
    let name = output
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| recipient(s, env::var("HERDR_WORKSPACE_ID").ok().as_deref()))
        .ok_or_else(invalid)?;
    if output.parent().ok_or_else(invalid)?.canonicalize()? != dir.canonicalize()? {
        return Err(invalid());
    }
    let _lock = super::lock(&dir, ".binding")?;
    let dest = dir.join(name);
    match dest.symlink_metadata() {
        Ok(m)
            if m.is_file()
                && m.uid() == rustix::process::getuid().as_raw()
                && m.mode() & 0o7777 == 0o600 => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(invalid()),
    }
    save(root, &dest, None, None)?;
    println!("Binding created. Verify a round trip after cutover.");
    Ok(())
}
pub(crate) fn renew(paths: &Paths, id: &str, clear: bool) -> bool {
    let root = paths.claude.root();
    let dir = root.join("coordinator/watchers/bindings");
    let Ok(workspace) = env::var("HERDR_WORKSPACE_ID") else {
        return false;
    };
    if !super::owner_chars(&workspace) || workspace.is_empty() {
        return false;
    }
    let _lock = match super::lock(&dir, ".binding") {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("Cannot renew binding: {error}");
            return false;
        }
    };
    let mut coordinator = false;
    for name in [
        format!("architect-{workspace}.json"),
        "coordinator.json".into(),
    ] {
        let dest = dir.join(&name);
        let Some(binding) = existing(&dest) else {
            continue;
        };
        if !clear && binding["session_id"] != id {
            continue;
        }
        match save(root, &dest, Some(id), clear.then_some(&binding)) {
            Ok(()) => coordinator |= !clear && name == "coordinator.json",
            Err(error) => eprintln!("Cannot renew {name}: {error}"),
        }
    }
    coordinator
}

pub(crate) fn save(
    root: &Path,
    dest: &Path,
    expected: Option<&str>,
    prior: Option<&Value>,
) -> Result<()> {
    let socket = required("CLAUDE_CODE_MESSAGING_SOCKET")?;
    let token = required("CLAUDE_CODE_MESSAGING_TOKEN")?;
    let pid = Path::new(&socket)
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or_else(invalid)?;
    let record: Value = serde_json::from_str(&read(
        &root.join(format!("sessions/{pid}.json")),
        1024 * 1024,
    )?)?;
    if record["messagingSocketPath"] != socket {
        return Err(invalid_record("messagingSocketPath"));
    }
    if !record["sessionId"].is_string() || expected.is_some_and(|id| record["sessionId"] != id) {
        return Err(invalid_record("sessionId"));
    }
    let mark = process_mark(&record).ok_or_else(|| invalid_record("procStart or startedAt"))?;
    if prior.is_some_and(|b| b["pid"] != pid || b["proc_start"] != *mark) {
        return Err(invalid());
    }
    let binding = json!({"pid":pid,"socket":socket,"token":token,"session_id":record["sessionId"],"proc_start":mark});
    atomic(dest, &serde_json::to_vec(&binding)?)
}

fn existing(dest: &Path) -> Option<Value> {
    let meta = dest.symlink_metadata().ok()?;
    if !meta.is_file()
        || meta.uid() != rustix::process::getuid().as_raw()
        || meta.mode() & 0o7777 != 0o600
    {
        return None;
    }
    let binding: Value = serde_json::from_str(&read(dest, 65536).ok()?).ok()?;
    (binding["runtime"] != "codex").then_some(binding)
}
