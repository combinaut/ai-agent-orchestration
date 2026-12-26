use super::{Path, Result, env, fs, json, ok, start::worker};
use std::{os::unix::fs::symlink, path::PathBuf};

pub(super) fn fake(words: &[&str]) -> Result {
    let home = PathBuf::from(env::var_os("HOME").unwrap());
    let case = env::var("START_CASE")?;
    let data = match words {
        ["agent", "list"] => fake_listing(&home, &case),
        ["server"] => return fs::write(home.join("ready"), "").map_err(Into::into),
        ["workspace", "list"] => workspaces(&case),
        ["pane", "list"] => json!({"panes":[
            {"workspace_id":"w1","pane_id":"q","agent_status":"unknown","cwd":home},
            {"workspace_id":"w2","pane_id":"p","agent_status":"unknown","cwd":home}
        ]}),
        ["pane", "process-info", "--pane", id] => {
            let group = match case.as_str() {
                "unknown" => return Ok(()),
                "program" => 2,
                _ if *id == "q" => 2,
                _ => 1,
            };
            json!({"process_info":{"pane_id":id,"shell_pid":1,"foreground_process_group_id":group}})
        }
        ["workspace", "create", "--label", "Coordinator", "--focus"] => {
            json!({"root_pane":{"pane_id":"n","cwd":home}})
        }
        ["agent", "focus", "p"] => json!({"agent":{"pane_id":"p"}}),
        ["agent", "start", args @ ..] => fake_start(args, &case),
        ["pane", "read", "p" | "n", ..] => {
            println!("{}", prompt(&case));
            return Ok(());
        }
        [] => return fs::write(home.join("attached"), "").map_err(Into::into),
        _ => panic!("{words:?}"),
    };
    println!("{}", json!({"result":data}));
    Ok(())
}

fn prompt(case: &str) -> &'static str {
    match case {
        "trust" => "Trust this folder?",
        "typed" => "user@host ~ % draft",
        "starship" => "project on main\n❯",
        "bash" => "bash-3.2$",
        _ => "user@host ~ %",
    }
}

fn workspaces(case: &str) -> serde_json::Value {
    let space = |id| json!({"label":"Coordinator","workspace_id":id,"pane_count":1,"tab_count":1});
    match case {
        "multiple" => json!({"workspaces":[space("w1"),space("w2")]}),
        "restored" | "typed" | "occupied" | "unknown" | "program" | "starship" | "bash"
        | "default" => {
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
    if case == "running" {
        return json!({"agents":[{"pane_id":"p","tokens":{"role":"coordinator"}}]});
    }
    if case == "occupied" {
        return json!({"agents":[{"pane_id":"p","name":"worker"}]});
    }
    json!({"agents":[]})
}

fn boots(case: &str) -> bool {
    matches!(case, "cold" | "default" | "starship" | "bash")
}

fn reuses(case: &str) -> bool {
    matches!(case, "restored" | "multiple") || (boots(case) && case != "cold")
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
        ("occupied", true),
        ("trust", true),
        ("running", true),
        ("running", false),
        ("signed-out", false),
    ] {
        check(case, inside)?;
    }
    concurrent_start()
}

fn concurrent_start() -> Result {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    symlink("/usr/bin/false", home.join("launchctl"))?;
    symlink("/usr/bin/true", home.join("claude"))?;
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

fn check(case: &str, inside: bool) -> Result {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    let log = home.join("calls");
    let signed_out = case == "signed-out";
    symlink("/usr/bin/false", home.join("launchctl"))?;
    let claude = if signed_out {
        "/usr/bin/false"
    } else {
        "/usr/bin/true"
    };
    symlink(claude, home.join("claude"))?;
    let out = worker(home)?
        .arg("start")
        .env("PATH", home)
        .env("HERDR_MARK", &log)
        .env("START_CASE", case)
        .env("HERDR_ENV", if inside { "1" } else { "0" })
        .output()?;
    if signed_out {
        assert!(!out.status.success());
        let error = String::from_utf8(out.stderr)?;
        assert_eq!(error.lines().count(), 1);
        assert!(error.contains("claude auth login"));
        assert!(!log.exists());
        return Ok(());
    }
    verify(case, home, &ok(out)?, &fs::read_to_string(log)?);
    assert_eq!(home.join("attached").exists(), !inside);
    Ok(())
}

fn verify(case: &str, home: &Path, output: &str, calls: &str) {
    if case == "trust" {
        assert!(output.contains(&format!(
            "Pane n: Claude asks whether you trust {}.",
            home.display()
        )));
    }
    let existing = case == "running";
    assert_eq!(output.contains("already running"), existing);
    assert_eq!(calls.contains("agent focus p"), existing);
    assert_eq!(calls.matches("agent start").count(), usize::from(!existing));
    assert_eq!(
        calls.contains("workspace create"),
        !existing && !reuses(case),
        "{case}: {calls}"
    );
    assert_eq!(calls.contains("server\n"), boots(case), "{case}: {calls}");
}
