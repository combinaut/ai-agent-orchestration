use super::*;
pub(super) fn question_hook() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions)?;
    let file = sessions.join(format!("{}.json", std::process::id()));
    fs::write(&file, json!({"sessionId":"sid","startedAt":1}).to_string())?;
    let mut agent = worker(home)?;
    agent.env("START_CASE", "question").arg("agents");
    let hook = |event: &str| -> Result {
        let mut child = worker(home)?
            .arg("claude-event")
            .env("HERDR_PANE_ID", "p")
            .stdin(std::process::Stdio::piped())
            .spawn()?;
        use std::io::Write;
        write!(
            child.stdin.take().unwrap(),
            "{}",
            json!({"session_id":"sid","hook_event_name":event,"tool_name":"AskUserQuestion","tool_use_id":"tool1","tool_input":{"questions":[{"question":"Which fruit?"}]}})
        )?;
        assert!(child.wait()?.success());
        Ok(())
    };
    let todo = || -> Result<String> {
        let mut cmd = worker(home)?;
        cmd.env("START_CASE", "question")
            .env("ORCH_USER_TODO_STATUS_DIR", home.join("status"))
            .env("ORCH_USER_TODO_OUTPUT", home.join("output"))
            .env("ORCH_USER_TODO_STATE", home.join("state"))
            .args(["watch", "todo", "--once", "--state-dir"])
            .arg(home.join("watch"));
        ok(cmd.output()?)?;
        Ok(fs::read_to_string(home.join("output"))?)
    };
    fs::create_dir(home.join("status"))?;
    hook("PreToolUse")?;
    assert!(todo()?.contains("Which fruit?"));
    hook("PostToolUse")?;
    assert!(!todo()?.contains("Which fruit?"));
    for end in [
        "PostToolUse",
        "PostToolUseFailure",
        "Stop",
        "SessionStart",
        "SessionEnd",
    ] {
        hook("PreToolUse")?;
        assert!(ok(agent.output()?)?.contains("blocked"));
        hook(end)?;
        assert!(ok(agent.output()?)?.contains("idle"));
    }
    hook("PreToolUse")?;
    fs::remove_file(file)?;
    assert!(ok(agent.output()?)?.contains("idle"));
    Ok(())
}

pub(super) fn restored_chat() -> Result {
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let pid = std::process::id();
    let dir = home.join(".claude/coordinator/watchers/bindings");
    fs::create_dir_all(&dir)?;
    let binding = dir.join("coordinator.json");
    fs::write(&binding, json!({"session_id":"sid","pid":1}).to_string())?;
    fs::set_permissions(&binding, fs::Permissions::from_mode(0o600))?;
    let socket = format!(
        "/tmp/cc-socks-{}/{pid}.sock",
        rustix::process::getuid().as_raw()
    );
    fs::create_dir_all(PathBuf::from(&socket).parent().unwrap())?;
    let listener = UnixListener::bind(&socket)?;
    let _cleanup = tempfile::TempPath::try_from_path(&socket)?;
    listener.set_nonblocking(true)?;
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions)?;
    fs::write(
        sessions.join(format!("{pid}.json")),
        json!({"sessionId":"sid","startedAt":1,"messagingSocketPath":socket}).to_string(),
    )?;
    let mut hook = worker(home)?
        .arg("claude-event")
        .env("HERDR_PANE_ID", "p")
        .env("HERDR_WORKSPACE_ID", "w2")
        .env("CLAUDE_CODE_MESSAGING_SOCKET", &socket)
        .env("CLAUDE_CODE_MESSAGING_TOKEN", "test-token")
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    use std::io::{Read, Write};
    write!(
        hook.stdin.take().unwrap(),
        "{}",
        json!({"session_id":"sid","hook_event_name":"SessionStart","source":"resume"})
    )?;
    assert!(hook.wait()?.success());
    let fresh: serde_json::Value = serde_json::from_str(&fs::read_to_string(binding)?)?;
    assert_eq!(fresh["pid"], pid);
    symlink("/usr/bin/true", home.join("claude"))?;
    let mut start = worker(home)?;
    start
        .arg("start")
        .env("PATH", home)
        .env("HERDR_MARK", home.join("calls"))
        .env("START_CASE", "resume");
    ok(start.output()?)?;
    ok(start.output()?)?;
    let mut message = String::new();
    listener.accept()?.0.read_to_string(&mut message)?;
    assert!(message.contains("feed"));
    assert!(listener.accept().is_err());
    assert_eq!(
        fs::read_to_string(home.join("calls"))?
            .matches("pane run t")
            .count(),
        1
    );
    Ok(())
}
