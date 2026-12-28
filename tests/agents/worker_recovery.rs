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

pub(super) fn agy_recovers_resume_id_without_herdr_session() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let store = home.join(".gemini/antigravity-cli/conversations");
    fs::create_dir_all(&store)?;
    let db = rusqlite::Connection::open(store.join(format!("{ID}.db")))?;
    db.execute_batch("CREATE TABLE trajectory_metadata_blob(data BLOB)")?;
    let uri = format!("file://{}", home.display());
    let mut metadata = Vec::new();
    prost::encoding::encode_key(1, prost::encoding::WireType::LengthDelimited, &mut metadata);
    prost::encoding::encode_varint(uri.len() as u64, &mut metadata);
    metadata.extend_from_slice(uri.as_bytes());
    db.execute(
        "INSERT INTO trajectory_metadata_blob VALUES (?)",
        [metadata],
    )?;
    let line = ok(close_command(home)?
        .env("MISSING_ID", "1")
        .env("KIND", "agy")
        .output()?)?;
    assert!(
        line.ends_with(&format!("agy --conversation {ID}\n")),
        "{line}"
    );
    Ok(())
}

pub(super) fn renamed_architect_uses_the_migrated_status_file() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let dir = home.join("custom status");
    fs::create_dir(&dir)?;
    let first = dir.join("arch-lead.md");
    let second = dir.join("architect-lead.md");
    fs::write(&first, "## Waits on the user\n- Decide\n")?;
    fs::write(&second, "## Closed workers\n- Existing recovery\n")?;
    let out = worker(home)?
        .env("ORCH_USER_TODO_STATUS_DIR", &dir)
        .args([
            "architect",
            "status-path",
            "a",
            "--from",
            "arch-lead",
            "--from",
            "architect-lead",
        ])
        .output()?;
    let path = dir.join("workspace-a.md");
    assert_eq!(ok(out)?.trim(), path.to_str().ok_or("status path")?);
    assert!(!first.exists() && !second.exists());
    let line = ok(close_command(home)?
        .env("LEAD", "new-lead")
        .env("ORCH_USER_TODO_STATUS_DIR", &dir)
        .output()?)?;
    let content = fs::read_to_string(path)?;
    assert!(content.contains("- Decide"));
    assert!(content.contains("- Existing recovery"));
    assert!(content.contains(&line));
    Ok(())
}
