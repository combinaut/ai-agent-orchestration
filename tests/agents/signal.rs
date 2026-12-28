use super::{Path, Result, Stdio, cli, files, fs, record};
use std::os::unix::fs::PermissionsExt;
pub(super) fn foreground(pane: &str) -> Result<Vec<super::Value>> {
    if let Ok(pids) = std::env::var("LIVE_PIDS") {
        return pids
            .split(',')
            .map(|pid| Ok(super::json!({"pid":pid.parse::<u32>()?})))
            .collect();
    }
    if std::env::var("CALLER").as_deref().unwrap_or("p") != pane {
        return Ok(vec![super::json!({"pid":0})]);
    }
    let pid = rustix::process::getppid()
        .ok_or("no parent")?
        .as_raw_nonzero()
        .get();
    Ok(vec![super::json!({"pid":pid})])
}
pub(super) fn checks() -> Result {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let out = cli(home, false, "missing")?.arg("heartbeat").output()?;
    assert_eq!(out.status.code(), Some(1));
    let refusal = String::from_utf8(out.stderr)?;
    assert!(refusal.contains("started with & or a ( ... &) subshell"));
    assert!(refusal.contains("run_in_background"));
    assert!(!files(home).exists());
    let out = cli(home, false, "p")?
        .env("HERDR_PANE_ID", "q")
        .arg("heartbeat")
        .output()?;
    assert!(out.status.success());
    assert_eq!(record(&files(home), "pane-")?["recovered_from"], "q");
    missing_report(home)?;
    denied(home)?;
    capacity()?;
    contention(home)?;
    cancel(home)?;
    let out = cli(home, false, "p")?
        .args(["ask", "--question", "choose", "--timeout", "0.25"])
        .output()?;
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)?.contains("timed out after 0.25s"));
    Ok(())
}
fn denied(home: &Path) -> Result {
    let panel = home.join("private");
    fs::create_dir(&panel)?;
    fs::set_permissions(&panel, fs::Permissions::from_mode(0o555))?;
    for old in [false, true] {
        let out = cli(home, old, "p")?
            .env("ORCH_USER_QUESTIONS_DIR", &panel)
            .arg("list")
            .output()?;
        assert_eq!(
            out.status.code(),
            Some(73),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8(out.stderr)?.contains("run this command escalated"));
    }
    fs::set_permissions(&panel, fs::Permissions::from_mode(0o700))?;
    Ok(())
}
fn cancel(home: &Path) -> Result {
    use rustix::process::{Pid, Signal, kill_process};
    let child = cli(home, false, "p")?
        .args(["ask", "--question", "cancel", "--timeout", "5"])
        .stderr(Stdio::piped())
        .spawn()?;
    let question = record(&files(home), "signal-")?;
    kill_process(Pid::from_child(&child), Signal::TERM)?;
    let out = child.wait_with_output()?;
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)?.contains("cancelled"));
    assert!(
        !files(home)
            .join(format!("{}.json", question["id"].as_str().ok_or("id")?))
            .exists()
    );
    Ok(())
}
fn capacity() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let dir = files(home);
    fs::create_dir_all(&dir)?;
    for i in 0..200 {
        fs::write(
            dir.join(format!("signal-{i:032x}.json")),
            r#"{"pane":"another"}"#,
        )?;
    }
    let out = cli(home, false, "p")?
        .args(["ask", "--question", "full", "--timeout", "1"])
        .output()?;
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)?.contains("capacity reached (200)"));
    Ok(())
}
fn contention(home: &Path) -> Result {
    let lock = fs::File::options()
        .append(true)
        .open(home.join(".claude/coordinator/questions/.answers.lock"))?;
    lock.lock()?;
    let out = cli(home, false, "p")?
        .args(["ask", "--question", "busy", "--timeout", "0.25"])
        .output()?;
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)?.contains("question timed out after 0.25s before creation")
    );
    assert!(super::find(&files(home), "signal-").is_none());
    Ok(())
}

fn missing_report(home: &Path) -> Result {
    let out = cli(home, false, "p")?
        .args([
            "done",
            "--outcome",
            "succeeded",
            "--report",
            "missing.md",
            "--summary",
            "done",
        ])
        .output()?;
    assert!(String::from_utf8(out.stderr)?.contains("missing.md"));
    Ok(())
}
