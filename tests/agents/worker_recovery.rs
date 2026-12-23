use super::{Path, Result, fs, json, ok, worker};

const ID: &str = "a7e13076-194f-4892-8645-9d54134bad32";

pub(super) fn mapped_resume_requires_the_current_foreground_session() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let root = home.join(".claude");
    let map = root.join("context-usage/panes");
    fs::create_dir_all(&map)?;
    fs::write(map.join("p"), format!("{ID}\n"))?;
    let sessions = root.join("sessions");
    fs::create_dir_all(&sessions)?;
    let pid = std::process::id();
    let session = sessions.join(format!("{pid}.json"));
    let now = jiff::Timestamp::now().as_millisecond();
    let mut cmd = close_command(home)?;
    cmd.env("MISSING_ID", "1").env("LIVE_PIDS", pid.to_string());
    for (id, started, accepted) in [(ID, now, true), (ID, 0, false), ("other", now, false)] {
        fs::write(
            &session,
            json!({"pid":pid,"sessionId":id,"startedAt":started}).to_string(),
        )?;
        let out = cmd.output()?;
        let warning = String::from_utf8(out.stderr.clone())?;
        let line = ok(out)?;
        assert_eq!(
            line.ends_with(&format!("claude --resume {ID}\n")),
            accepted,
            "{line}"
        );
        assert_eq!(
            warning.contains("WARNING: p closed without a verified resume session ID."),
            !accepted
        );
        assert_eq!(line.contains("resume: session ID unavailable"), !accepted);
    }
    ambiguous_foreground_sessions_have_no_resume_id()
}

fn ambiguous_foreground_sessions_have_no_resume_id() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let root = home.join(".claude");
    let map = root.join("context-usage/panes");
    let sessions = root.join("sessions");
    fs::create_dir_all(&map)?;
    fs::create_dir_all(&sessions)?;
    fs::write(map.join("p"), format!("{ID}\n"))?;
    let pid = std::process::id();
    let parent = rustix::process::getppid()
        .ok_or("no parent")?
        .as_raw_nonzero()
        .get();
    let now = jiff::Timestamp::now().as_millisecond();
    for (process, session) in [(pid, ID), (u32::try_from(parent)?, "another-session")] {
        fs::write(
            sessions.join(format!("{process}.json")),
            json!({"pid":process,"sessionId":session,"startedAt":now}).to_string(),
        )?;
    }
    let out = close_command(home)?
        .env("MISSING_ID", "1")
        .env("LIVE_PIDS", format!("{pid},{parent}"))
        .output()?;
    assert!(String::from_utf8_lossy(&out.stderr).contains("without a verified resume session ID"));
    assert!(ok(out)?.contains("resume: session ID unavailable"));
    Ok(())
}

fn close_command(home: &Path) -> Result<std::process::Command> {
    let mut cmd = worker(home)?;
    cmd.env("HERDR_PANE_ID", "q")
        .env("HERDR_WORKSPACE_ID", "a")
        .args(["worker", "close", "p", "--task", "job"]);
    Ok(cmd)
}
