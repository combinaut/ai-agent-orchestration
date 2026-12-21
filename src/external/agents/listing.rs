use crate::external::setup::child::capture_command;
use serde_json::Value;
use std::{collections::HashMap, env, time::Duration};
use subprocess::{Exec, Redirection};

fn rows(binary: &str, kind: &str) -> Result<Vec<Value>, String> {
    let output = capture_command(
        Exec::cmd(binary)
            .args([kind, "list"])
            .stdin(Redirection::Null),
        Duration::from_secs(30),
    )
    .map_err(|e| e.to_string())?;
    let mut body = [&output.stdout, &output.stderr]
        .into_iter()
        .find_map(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .unwrap_or_default();
    if !output.status.success() {
        let raw = String::from_utf8_lossy(&output.stderr);
        return Err(body
            .pointer("/error/message")
            .and_then(Value::as_str)
            .into_iter()
            .chain([raw.trim()])
            .find(|s| !s.is_empty())
            .map_or_else(|| output.status.to_string(), str::to_owned));
    }
    let key = format!("{kind}s");
    body.get_mut("result")
        .and_then(|r| r.get_mut(&key))
        .and_then(Value::as_array_mut)
        .filter(|a| a.iter().all(Value::is_object))
        .map(std::mem::take)
        .ok_or_else(|| format!("unexpected output (result.{key} is not a list of objects)"))
}

fn field<'a>(row: &'a Value, path: &str) -> &'a str {
    row.pointer(path)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("-")
}

fn line(agent: &Value, owners: &HashMap<&str, &str>, home: &str) -> String {
    let [name, pane, kind, status, workspace, role, cwd] = [
        "/name",
        "/pane_id",
        "/agent",
        "/agent_status",
        "/workspace_id",
        "/tokens/role",
        "/cwd",
    ]
    .map(|key| field(agent, key));
    let owner = owners.get(workspace).copied().unwrap_or("-");
    let path = cwd
        .strip_prefix(home)
        .filter(|rest| !home.is_empty() && (rest.is_empty() || rest.starts_with('/')))
        .map_or_else(|| cwd.to_owned(), |rest| format!("~{rest}"));
    format!("{name} {pane} {kind} {status} {workspace} owner={owner} role={role} {path}")
}

pub(crate) fn lines() -> Result<String, String> {
    let binary = ["HERDR_BIN_PATH", "ORCH_HERDR_BIN"]
        .into_iter()
        .find_map(|key| env::var(key).ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "herdr".into());
    let agents = rows(&binary, "agent")?;
    let spaces = rows(&binary, "workspace").unwrap_or_default();
    let owners = spaces
        .iter()
        .map(|row| (field(row, "/workspace_id"), field(row, "/tokens/owner")))
        .collect();
    let home = env::var("HOME").unwrap_or_default();
    Ok(agents
        .iter()
        .map(|a| line(a, &owners, &home))
        .collect::<Vec<_>>()
        .join("\n"))
}
