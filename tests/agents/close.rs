use super::{Path, Result, Value, env, fs, json, ok, start::worker};

pub(super) fn fake(words: &[&str]) -> Result<Value> {
    let home = env::var("HOME")?;
    match words {
        ["agent", "get", "q"] => Ok(
            json!({"agent":{"tokens":{"role":"architect"},"name":env::var("LEAD").unwrap_or_else(|_|"lead".into()),"workspace_id":"a"}}),
        ),
        ["agent", "get", "p"] if env::var_os("EMPTY").is_some() => {
            println!("{}", json!({"error":{"code":"agent_not_found"}}));
            std::process::exit(1)
        }
        ["agent", "get", "p"] if env::var_os("LOOKUP").is_some() => Err("lookup failed".into()),
        ["agent", "get", "p"] if env::var_os("MISSING_ID").is_some() => {
            let kind = env::var("KIND").unwrap_or_else(|_| "claude".into());
            Ok(json!({"agent":{"name":"job","pane_id":"p","agent":kind,"workspace_id":"w"}}))
        }
        ["workspace", "get", "w"] if env::var_os("PARTIAL").is_some() => {
            print!("partial\tcell");
            std::process::exit(1)
        }
        ["agent", "get", "p"] => Ok(
            json!({"agent":{"name":"job","workspace_id":"w","agent_session":{"agent":env::var("KIND").unwrap_or_else(|_|"codex".into()),"value":"session"}}}),
        ),
        ["workspace", "get", "w"] => Ok(
            json!({"workspace":{"label":"label\ttwo\n","tokens":{"owner":"a"},"worktree":{"checkout_path":home}}}),
        ),
        ["pane", "close", "p"] if env::var_os("FAIL").is_none() => {
            fs::write(Path::new(&home).join("closed"), "p")?;
            std::process::exit(0)
        }
        ["-p", "99999999", "-o", "tty="] => {
            println!("{}", env::var("FAKE_TTY")?);
            std::process::exit(0)
        }
        _ => Err("unexpected Herdr command".into()),
    }
}

pub(super) fn checks() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let mut cmd = worker(home)?;
    cmd.env("HERDR_PANE_ID", "q").env("HERDR_WORKSPACE_ID", "a");
    cmd.args(["worker", "close", "p", "--task", "one\ntwo"]);
    let root = home.join(".claude/coordinator");
    let marker = root.join("watchers/prod-context/closed/p");
    let status = root.join("status/workspace-a.md");
    let failed = cmd.env("FAIL", "1").output()?;
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        String::from_utf8(failed.stderr)?
            .contains("close-worker: p was not closed; no recovery line written")
    );
    assert!(!marker.exists());
    assert!(!status.exists());
    let s = ok(cmd.env_remove("FAIL").output()?)?;
    assert!(s.contains("p (job): one two | report none | branch unknown"));
    assert!(s.ends_with("resume: codex resume session\n"));
    assert!(marker.exists());
    assert!(fs::read_to_string(&status)?.contains(&s));
    check_ledger(&root)?;
    failure_codes(cmd, &status)?;
    pane(home)?;
    worker_recovery::mapped_resume_requires_the_current_foreground_session()?;
    worker_recovery::renamed_architect_uses_the_migrated_status_file()?;
    worker_recovery::agy_recovers_resume_id_without_herdr_session()
}
fn check_ledger(root: &Path) -> Result {
    let ledger = fs::read_to_string(root.join("usage-ledger.tsv"))?;
    assert_eq!(ledger.lines().count(), 2);
    assert!(ledger.contains("\ta\tlabel two\tjob\tp\tsession\t\t\n"));
    Ok(())
}
fn failure_codes(mut cmd: std::process::Command, status: &Path) -> Result {
    let error = cmd.env("ORCH_USER_TODO_STATUS_DIR", status).output()?;
    assert_eq!(error.status.code(), Some(4));
    let msg = String::from_utf8(error.stderr)?;
    assert!(msg.contains("closed, but the status file is unwritable"));
    assert!(msg.contains("p (job): one two | report none | branch unknown"));
    let denied = cmd.env("HERDR_WORKSPACE_ID", "b").output()?;
    assert_eq!(denied.status.code(), Some(3));
    assert_eq!(
        String::from_utf8(denied.stderr)?,
        "close-worker: refused: the caller q is not a named architect pane\n"
    );
    Ok(())
}

fn pane(home: &Path) -> Result {
    let bad = worker(home)?
        .args(["worker", "close", "../bad", "--task", "x"])
        .output()?;
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(bad.stderr)?,
        "close-worker: not a pane id: ../bad\n"
    );
    let bad = worker(home)?
        .args(["pane", "title", "p", "a\nb"])
        .output()?;
    assert_eq!(bad.status.code(), Some(2));
    ok(worker(home)?.args(["pane", "close", "p"]).output()?)?;
    title(home)
}

fn title(home: &Path) -> Result {
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use std::io::Read;
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    grantpt(&master)?;
    unlockpt(&master)?;
    let path = ptsname(&master, vec![])?;
    let tty = path.to_str()?;
    let _slave = fs::File::open(tty)?;
    std::os::unix::fs::symlink(env::current_exe()?, home.join("ps"))?;
    let out = worker(home)?
        .env("PATH", home)
        .env("FAKE_TTY", tty)
        .args(["pane", "title", "p", "demo"])
        .output()?;
    ok(out)?;
    let mut bytes = [0; 9];
    fs::File::from(master).read_exact(&mut bytes)?;
    assert_eq!(&bytes, b"\x1b]0;demo\x07");
    Ok(())
}

#[path = "worker_recovery.rs"]
mod worker_recovery;
