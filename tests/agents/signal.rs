use super::{Path, Result, Stdio, cli, files, fs, record};
use std::os::unix::fs::PermissionsExt;
pub(super) fn checks() -> Result {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let out = cli(home, false, "missing")?.arg("heartbeat").output()?;
    assert_eq!(out.status.code(), Some(1));
    assert!(!files(home).exists());
    let out = cli(home, false, "p")?
        .env("HERDR_PANE_ID", "q")
        .arg("heartbeat")
        .output()?;
    assert!(out.status.success());
    assert_eq!(record(&files(home), "pane-")?["recovered_from"], "q");
    denied(home)?;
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
