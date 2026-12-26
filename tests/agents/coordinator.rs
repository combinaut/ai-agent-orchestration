use super::{Path, Result, env, fs, json, ok, start::worker};
use std::{os::unix::fs::symlink, path::PathBuf};
#[path = "coordinator/check.rs"]
mod check;
#[path = "coordinator/server.rs"]
mod server;
use check::{check, missing_herdr};

pub(super) fn fake(words: &[&str]) -> Result {
    let home = PathBuf::from(env::var_os("HOME").unwrap());
    let case = env::var("START_CASE")?;
    if matches!(words, ["pane", "read", ..]) {
        hooks::read_frame(words, &case, &home);
        return Ok(());
    }
    let data = match words {
        ["agent", "list"] => fake_listing(&home, &case),
        ["server"] => return server::serve(&home, &case),
        ["status", "server", "--json"] => {
            println!("{}", json!({"socket":home.join("herdr.sock")}));
            return Ok(());
        }
        ["workspace", "list"] => workspaces(&case),
        ["pane", "list"] => panes(&home, &case),
        ["pane", "run", "t", _] => json!({}),
        ["pane", "process-info", "--pane", id] => {
            let Some(data) = process_info(&case, id) else {
                return Ok(());
            };
            data
        }
        ["workspace", "create", "--label", "Coordinator", "--focus"] => {
            json!({"root_pane":{"pane_id":"n","cwd":home}})
        }
        ["agent", "focus", "p"] => json!({"agent":{"pane_id":"p"}}),
        ["agent", "prompt", "p", "/remote-control"] => json!(fs::write(home.join("sent"), "")?),
        ["agent", "start", args @ ..] => fake_start(args, &case),
        [] => return server::attach(&home, &case),
        _ => panic!("{words:?}"),
    };
    println!("{}", json!({"result":data}));
    Ok(())
}

fn process_info(case: &str, id: &str) -> Option<serde_json::Value> {
    let group = match case {
        "unknown" => return None,
        "program" => 2,
        _ if id == "q" => 2,
        _ => 1,
    };
    let data = json!({"pane_id":id,"shell_pid":1,"foreground_process_group_id":group});
    Some(json!({"process_info":data}))
}

fn prompt(case: &str) -> &'static str {
    match case {
        "trust" => "Trust this folder?",
        "typed" | "race" => "user@host ~ % draft",
        "starship" => "project on main\n❯",
        "bash" => "bash-3.2$",
        _ => "user@host ~ %",
    }
}

fn workspaces(case: &str) -> serde_json::Value {
    let space = |id| json!({"label":"Coordinator","workspace_id":id,"pane_count":1,"tab_count":1});
    match case {
        "multiple" => json!({"workspaces":[space("w1"),space("w2")]}),
        "restored" | "race" | "typed" | "occupied" | "unknown" | "program" | "starship"
        | "bash" | "default" => {
            json!({"workspaces":[space("w2")]})
        }
        _ => json!({"workspaces":[]}),
    }
}

fn fake_listing(home: &Path, case: &str) -> serde_json::Value {
    if boots(case) && !home.join("ready").exists() {
        eprintln!("{}", json!({"error":{"code":"server_not_running"}}));
        std::process::exit(1);
    }
    if case == "question" {
        return json!({"agents":[{"pane_id":"p","agent":"claude","workspace_id":"w2","agent_status":"idle","agent_session":{"value":"sid"},"tokens":{"role":"architect"},"name":"fruit"}]});
    }
    if case == "resume" {
        return json!({"agents":[{"pane_id":"p","agent":"claude","agent_status":"idle","agent_session":{"value":"sid"},"tokens":{"role":"coordinator"}}]});
    }
    if case == "running" {
        return json!({"agents":[{"pane_id":"p","tokens":{"role":"coordinator"}}]});
    }
    if case == "occupied" {
        return json!({"agents":[{"pane_id":"p","name":"worker"}]});
    }
    json!({"agents":[]})
}

fn boots(case: &str) -> bool {
    matches!(
        case,
        "resume" | "cold" | "race" | "default" | "starship" | "bash"
    )
}

fn reuses(case: &str) -> bool {
    matches!(
        case,
        "restored" | "multiple" | "default" | "starship" | "bash"
    )
}

fn fake_start(args: &[&str], case: &str) -> serde_json::Value {
    let pane = if reuses(case) { "p" } else { "n" };
    assert!(args.starts_with(&["coordinator", "--kind", "claude", "--pane", pane, "--"]));
    assert_eq!(args.last(), Some(&"/coordinate"));
    if case == "trust" {
        eprintln!(
            "{}",
            json!({"error":{"code":"agent_not_ready","message":"blocked at startup"}})
        );
        std::process::exit(1);
    }
    json!({"agent":{"agent":"claude"}})
}

pub(super) fn checks() -> Result {
    for (case, inside) in [
        ("cold", false),
        ("warm", false),
        ("warm", true),
        ("restored", true),
        ("multiple", true),
        ("program", true),
        ("unknown", true),
        ("default", false),
        ("starship", false),
        ("bash", false),
        ("typed", true),
        ("race", false),
        ("occupied", true),
        ("trust", true),
        ("running", true),
        ("running", false),
        ("signed-out", false),
    ] {
        check(case, inside)?;
    }
    check("missing-claude", false)?;
    concurrent_start()?;
    question_hook()?;
    restored_chat()
}

fn concurrent_start() -> Result {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    symlink("/usr/bin/false", home.join("launchctl"))?;
    symlink("/usr/bin/true", home.join("claude"))?;
    missing_herdr(home)?;
    let dir = home.join(".orch/state/start");
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("coordinator.lock"))?;
    lock.lock()?;
    let log = home.join("calls");
    let mut cmd = worker(home)?;
    cmd.arg("start")
        .env("PATH", home)
        .env("HERDR_MARK", &log)
        .env("START_CASE", "warm")
        .env("HERDR_ENV", "1");
    let out = cmd.output()?;
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr)?,
        "orch start: A Coordinator start is already running.\n"
    );
    assert!(!log.exists());
    drop(lock);
    ok(cmd.output()?)?;
    assert!(fs::read_to_string(log)?.contains("agent start"));
    Ok(())
}

#[path = "coordinator/hooks.rs"]
mod hooks;
use hooks::{question_hook, restored_chat};

fn panes(home: &Path, case: &str) -> serde_json::Value {
    if case == "resume" {
        return json!({"panes":[{"pane_id":"t","label":"To-do","agent_status":"unknown"}]});
    }
    json!({"panes":[
        {"workspace_id":"w1","pane_id":"q","agent_status":"unknown","cwd":home},
        {"workspace_id":"w2","pane_id":"p","agent_status":"unknown","cwd":home}
    ]})
}
