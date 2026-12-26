use super::{Client, Error, Exec, Herdr, Result, Value, env, read};
use serde_json::json;
use std::collections::{HashMap, HashSet};

pub(super) fn ancestors(client: &Client) -> Result<HashSet<u32>> {
    let output = read(
        Exec::cmd("ps").args(["-A", "-o", "pid=,ppid="]),
        client.deadline,
    )
    .map_err(|_| {
        Error::Invalid("cannot read caller process ancestry (sandbox?); run this command escalated")
    })?;
    let parents = String::from_utf8_lossy(&output)
        .lines()
        .map(parent)
        .collect::<Result<HashMap<_, _>>>()?;
    let mut pid = std::process::id();
    let mut seen = HashSet::new();
    while pid != 0 && seen.insert(pid) {
        pid = parents.get(&pid).copied().unwrap_or(0);
    }
    Ok(seen)
}

fn parent(line: &str) -> Result<(u32, u32)> {
    let mut nums = line
        .split_whitespace()
        .map(|s| s.parse().map_err(|_| Error::Invalid("invalid process id")));
    match (nums.next(), nums.next(), nums.next()) {
        (Some(pid), Some(parent_id), None) => Ok((pid?, parent_id?)),
        _ => Err(Error::Invalid("invalid process ancestry")),
    }
}

fn foreground(h: &impl Herdr, pane: &str, pids: &HashSet<u32>) -> Result<bool> {
    let Ok(data) = h.query(&["pane", "process-info", "--pane", pane]) else {
        return Ok(false);
    };
    let info = &data["process_info"];
    if info["pane_id"] != pane {
        return Err(Error::Invalid(
            "pane process identity changed during lookup; retry the command",
        ));
    }
    let processes = info["foreground_processes"]
        .as_array()
        .ok_or(Error::Invalid("invalid foreground processes"))?;
    Ok(processes
        .iter()
        .filter_map(|p| u32::try_from(p["pid"].as_u64()?).ok())
        .any(|p| pids.contains(&p)))
}

pub(crate) fn identity(client: &Client) -> Result<Value> {
    let work = client.query(&["workspace", "list"])?;
    let mut data = client.query(&["pane", "list"])?;
    let panes = data["panes"]
        .as_array_mut()
        .ok_or(Error::Invalid("missing panes"))?;
    let hint = env::var("HERDR_PANE_ID").unwrap_or_default();
    panes.sort_by_key(|p| p["pane_id"] != hint);
    let pids = ancestors(client)?;
    for row in panes {
        let pane = row["pane_id"]
            .as_str()
            .ok_or(Error::Invalid("missing pane"))?;
        if foreground(client, pane, &pids)? {
            return verified(&work, row, pane, &hint);
        }
    }
    Err(Error::Invalid(
        "cannot verify caller pane from live foreground processes; refusing inherited identity \
         (a command started with & or a ( ... &) subshell, also with nohup, is detached from its pane: \
         run it in the foreground; in Claude Code use the Bash tool's run_in_background, not a shell &)",
    ))
}

fn verified(work: &Value, row: &Value, pane: &str, hint: &str) -> Result<Value> {
    let ws = row["workspace_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Error::Invalid("missing workspace"))?;
    let workspace = work["workspaces"]
        .as_array()
        .and_then(|w| w.iter().find(|x| x["workspace_id"] == ws))
        .ok_or(Error::Invalid("unknown workspace"))?;
    let mut id = json!({"pane":pane,"workspace":ws,"owner":workspace["tokens"]["owner"]});
    if !row["agent"].is_null() {
        id["agent"] = row["agent"].clone();
    }
    if !hint.is_empty() && hint != pane {
        eprintln!("orch-signal: verified caller pane '{pane}'; ignored inherited pane '{hint}'");
        id["recovered_from"] = hint.into();
    }
    Ok(id)
}
