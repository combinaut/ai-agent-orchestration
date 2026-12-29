use crate::domain::agents::name_format::NameFormat;
use serde_json::Value;
use std::time::{Duration, Instant};
use subprocess::{Exec, Redirection};

fn run(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let mut child = Exec::cmd(program)
        .args(args.iter().copied())
        .stdin(Redirection::None)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .start()
        .ok()?;
    let result = read(&mut child);
    if result.is_none() {
        let _ = child.kill();
    }
    result
}

fn read(child: &mut subprocess::Job) -> Option<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let (output, _) = child
        .communicate()
        .ok()?
        .limit_time(Duration::from_secs(5))
        .limit_size(4 * 1024 * 1024)
        .read()
        .ok()?;
    let status = child
        .wait_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()??;
    status.success().then_some(output)
}

pub(super) fn report(herdr: &str, pane: &str, count: usize) {
    let tab = if count == 0 {
        ["--clear-token", "tabbar"]
    } else {
        ["--token", &format!("tabbar=To-do {count}")]
    };
    run(
        herdr,
        &[
            "pane",
            "report-metadata",
            pane,
            "--source",
            "orchestrate",
            "--token",
            &format!("todo={count}"),
            tab[0],
            tab[1],
        ],
    );
}

fn matches_owner(row: &Value, target: &str, format: &NameFormat) -> bool {
    row["name"] == target
        || row["terminal_title_stripped"] == target
        || row["tokens"]["session"] == target
        || (target == "Coordinator" && row["tokens"]["role"] == "coordinator")
        || matches_architect(row, target, format)
}

fn matches_architect(row: &Value, target: &str, format: &NameFormat) -> bool {
    use crate::external::status_file::{aliases, workspace};
    if !crate::domain::agents::architect::live_architect(row, format) {
        return false;
    }
    workspace(target).is_some_and(|space| row["workspace_id"] == space)
        || ["terminal_title_stripped", "terminal_title", "name"]
            .into_iter()
            .filter_map(|key| row[key].as_str())
            .chain(row["tokens"]["session"].as_str())
            .any(|name| aliases(name, format).iter().any(|alias| alias == target))
}

fn agent<'a>(rows: &'a Value, target: &str, format: &NameFormat) -> Option<&'a str> {
    let rows = rows["result"]["agents"].as_array()?;
    let direct = rows.iter().find(|r| {
        r["name"] == target
            && !matches!(
                r["tokens"]["role"].as_str(),
                Some("architect" | "coordinator")
            )
    });
    direct.or_else(|| {
        rows.iter()
            .filter(|r| matches_owner(r, target, format))
            .max_by_key(|r| r["revision"].as_u64().unwrap_or(0))
    })?["name"]
        .as_str()
}

pub(super) fn jump(herdr: &str, text: &str, owner: &str) -> Result<String, String> {
    let dest = text
        .rsplit_once(" -> ")
        .map(|(_, t)| t.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| owner.trim());
    target(herdr, dest)
}

pub(super) fn target(herdr: &str, dest: &str) -> Result<String, String> {
    let target = dest.trim();
    if target.is_empty() {
        return Err("no target".into());
    }
    if target.starts_with("https://") || target.starts_with("http://") {
        let opened = if cfg!(target_os = "macos") {
            run("open", &["-a", "Google Chrome", target])
        } else {
            run("xdg-open", &[target])
        };
        return opened
            .map(|_| format!("opened {target}"))
            .ok_or_else(|| format!("open failed: {target}"));
    }
    let bytes = run(herdr, &["agent", "list"]).ok_or("agent list failed")?;
    let list = serde_json::from_slice(&bytes).unwrap_or_default();
    let name = agent(&list, target, &crate::external::settings::name_format())
        .ok_or_else(|| format!("not found: {target}"))?;
    run(herdr, &["agent", "focus", name])
        .map(|_| format!("focused {name}"))
        .ok_or_else(|| format!("focus failed: {name}"))
}

#[cfg(test)]
#[test]
fn workspace_stem_focuses_live_architect_in_that_workspace() {
    let list = serde_json::json!({
        "result": {
            "agents": [
                {"workspace_id": "w4", "name": "worker-1", "tokens": {"role": "worker"}},
                {"workspace_id": "w4", "name": "billing", "tokens": {"role": "architect"}}
            ]
        }
    });
    assert_eq!(
        agent(&list, "workspace-w4", &NameFormat::default()),
        Some("billing")
    );
}

#[test]
fn legacy_status_names_focus_live_architect() {
    let list = serde_json::json!({"result":{"agents":[
        {"name":"billing","terminal_title_stripped":"Architect::Billing"},
        {"name":"worker","tokens":{"role":"worker","session":"Billing"}}
    ]}});
    for target in ["architect-Billing", "arch-Billing"] {
        assert_eq!(
            agent(&list, target, &NameFormat::default()),
            Some("billing")
        );
    }
}
