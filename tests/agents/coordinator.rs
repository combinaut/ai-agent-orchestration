use super::{Result, env, fs, json, ok, start::worker};
use std::{os::unix::fs::symlink, path::PathBuf};

pub(super) fn fake(words: &[&str]) -> Result {
    let home = PathBuf::from(env::var_os("HOME").unwrap());
    let case = env::var("START_CASE")?;
    let data = match words {
        ["agent", "list"] if case == "cold" && !home.join("ready").exists() => {
            eprintln!("{}", json!({"error":{"code":"server_not_running"}}));
            std::process::exit(1);
        }
        ["server"] => {
            fs::write(home.join("ready"), "")?;
            return Ok(());
        }
        ["agent", "list"] if case == "running" => {
            json!({"agents":[{"pane_id":"p","tokens":{"role":"coordinator"}}]})
        }
        ["agent", "list"] => json!({"agents":[]}),
        ["workspace", "create", "--label", "Coordinator", "--focus"] => {
            json!({"root_pane":{"pane_id":"p"}})
        }
        ["agent", "focus", "p"] => json!({"agent":{"pane_id":"p"}}),
        ["agent", "start", args @ ..] => {
            assert!(args.starts_with(&["coordinator", "--kind", "claude", "--pane", "p", "--"]));
            assert_eq!(args.last(), Some(&"/coordinate"));
            json!({"agent":{"agent":"claude"}})
        }
        [] => return fs::write(home.join("attached"), "").map_err(Into::into),
        _ => panic!("{words:?}"),
    };
    println!("{}", json!({"result":data}));
    Ok(())
}

pub(super) fn checks() -> Result {
    for (case, inside) in [
        ("cold", false),
        ("warm", false),
        ("warm", true),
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
    symlink(
        if signed_out {
            "/usr/bin/false"
        } else {
            "/usr/bin/true"
        },
        home.join("claude"),
    )?;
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
    verify(case, &ok(out)?, &fs::read_to_string(log)?);
    assert_eq!(home.join("attached").exists(), !inside);
    Ok(())
}

fn verify(case: &str, output: &str, calls: &str) {
    let existing = case == "running";
    assert_eq!(output.contains("already running"), existing);
    assert_eq!(calls.contains("agent focus p"), existing);
    assert_eq!(calls.matches("agent start").count(), usize::from(!existing));
    assert_eq!(calls.contains("workspace create"), !existing);
    assert_eq!(
        calls.contains("server\n"),
        case == "cold",
        "{case}: {calls}"
    );
}
