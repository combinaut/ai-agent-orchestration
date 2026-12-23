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

fn recipient(name: &str) -> bool {
    if name == "coordinator.json" {
        return true;
    }
    let Some(id) = name
        .strip_prefix("architect-")
        .and_then(|s| s.strip_suffix(".json"))
    else {
        return false;
    };
    !id.is_empty()
        && super::owner_chars(id)
        && env::var("HERDR_WORKSPACE_ID").map_or(true, |w| w.is_empty() || w == id)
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
        .filter(|s| recipient(s))
        .ok_or_else(invalid)?;
    if output.parent().ok_or_else(invalid)?.canonicalize()? != dir.canonicalize()? {
        return Err(invalid());
    }
    let dest = dir.join(name);
    match dest.symlink_metadata() {
        Ok(m)
            if m.is_file()
                && m.uid() == rustix::process::getuid().as_raw()
                && m.mode() & 0o7777 == 0o600 => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(invalid()),
    }
    save(root, &dest)
}
fn save(root: &Path, dest: &Path) -> Result<()> {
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
    if !record["sessionId"].is_string() {
        return Err(invalid_record("sessionId"));
    }
    let mark = process_mark(&record).ok_or_else(|| invalid_record("procStart or startedAt"))?;
    let binding = json!({"pid":pid,"socket":socket,"token":token,"session_id":record["sessionId"],"proc_start":mark});
    atomic(dest, &serde_json::to_vec(&binding)?)?;
    println!("Binding created. Verify a round trip after cutover.");
    Ok(())
}
