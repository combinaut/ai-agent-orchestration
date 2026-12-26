use super::*;
use std::{
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener},
};
pub(super) fn question_hook() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions)?;
    let file = sessions.join(format!("{}.json", std::process::id()));
    fs::write(&file, json!({"sessionId":"sid","startedAt":1}).to_string())?;
    let mut agent = worker(home)?;
    agent.env("START_CASE", "question").arg("agents");
    let hook = |event: &str| question(home, event);
    fs::create_dir(home.join("status"))?;
    hook("PreToolUse")?;
    check_repair(home, &mut agent)?;
    hook("PreToolUse")?;
    assert!(todo(home)?.contains("Which fruit?"));
    hook("PostToolUse")?;
    assert!(!todo(home)?.contains("Which fruit?"));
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
    check_cancel(home, &mut agent)?;
    hook("PreToolUse")?;
    fs::remove_file(file)?;
    assert!(ok(agent.output()?)?.contains("idle"));
    Ok(())
}

fn check_repair(home: &Path, agent: &mut std::process::Command) -> Result {
    let mut repair = worker(home)?;
    repair
        .env("START_CASE", "question")
        .args(["repair-remote-control", "p"]);
    assert_eq!(repair.output()?.status.code(), Some(3));
    assert!(!home.join("sent").exists());
    check_cancel(home, agent)?;
    fs::write(home.join("race"), "")?;
    assert_eq!(repair.output()?.status.code(), Some(3));
    assert!(!home.join("sent").exists());
    fs::remove_file(home.join("race"))?;
    fs::remove_file(home.join(".orch/state/questions/p.json"))?;
    ok(repair.output()?)?;
    assert!(home.join("sent").exists());
    fs::remove_file(home.join("cancelled"))?;
    Ok(())
}

pub(super) fn restored_chat() -> Result {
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
    fs::write(home.join("draft"), "")?;
    symlink("/usr/bin/true", home.join("claude"))?;
    let mut start = worker(home)?;
    start
        .arg("start")
        .env("PATH", home)
        .env("HERDR_MARK", home.join("calls"))
        .env("START_CASE", "resume");
    ok(start.output()?)?;
    ok(start.output()?)?;
    renew(home, &socket, &binding, pid, "resume", "sid")?;
    verify_restart(home, &listener)?;
    renew(home, &socket, &binding, pid, "clear", "new-id")
}

fn verify_restart(home: &Path, listener: &UnixListener) -> Result {
    let mut message = String::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !home.join("read-draft").exists() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(listener.accept().is_err());
    fs::remove_file(home.join("draft"))?;
    loop {
        if let Ok((mut stream, _)) = listener.accept() {
            stream.set_nonblocking(false)?;
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
            stream.read_to_string(&mut message)?;
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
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

fn question_frame(home: &Path) {
    if home.join("race").exists() {
        fs::write(home.join(".orch/state/questions/p.json"), "{}").unwrap();
    }
    if home.join("cancelled").exists() {
        println!("───\n❯\n───");
    } else {
        println!("Ask · Which fruit?");
    }
}
fn todo(home: &Path) -> Result<String> {
    let mut cmd = worker(home)?;
    cmd.env("START_CASE", "question")
        .env("ORCH_USER_TODO_STATUS_DIR", home.join("status"))
        .env("ORCH_USER_TODO_OUTPUT", home.join("output"))
        .env("ORCH_USER_TODO_STATE", home.join("state"))
        .args(["watch", "todo", "--once", "--state-dir"])
        .arg(home.join("watch"));
    ok(cmd.output()?)?;
    Ok(fs::read_to_string(home.join("output"))?)
}

fn question(home: &Path, event: &str) -> Result {
    let mut child = worker(home)?
        .arg("claude-event")
        .env("HERDR_PANE_ID", "p")
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    write!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"session_id":"sid","hook_event_name":event,"tool_name":"AskUserQuestion","tool_use_id":"tool1","tool_input":{"questions":[{"question":"Which fruit?"}]}})
    )?;
    assert!(child.wait()?.success());
    Ok(())
}

fn check_cancel(home: &Path, agent: &mut std::process::Command) -> Result {
    question(home, "PreToolUse")?;
    let question = home.join(".orch/state/questions/p.json");
    fs::File::open(question)?
        .set_times(fs::FileTimes::new().set_modified(std::time::SystemTime::UNIX_EPOCH))?;
    assert!(ok(agent.output()?)?.contains("blocked"));
    fs::write(home.join("cancelled"), "")?;
    assert!(ok(agent.output()?)?.contains("idle"));
    Ok(())
}

fn renew(home: &Path, socket: &str, binding: &Path, pid: u32, source: &str, id: &str) -> Result {
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions)?;
    fs::write(
        sessions.join(format!("{pid}.json")),
        json!({"sessionId":id,"startedAt":1,"messagingSocketPath":socket}).to_string(),
    )?;
    let mut hook = worker(home)?
        .arg("claude-event")
        .env("HERDR_PANE_ID", "p")
        .env("HERDR_WORKSPACE_ID", "w2")
        .env("START_CASE", "resume")
        .env("CLAUDE_CODE_MESSAGING_SOCKET", socket)
        .env("CLAUDE_CODE_MESSAGING_TOKEN", "test-token")
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    write!(
        hook.stdin.take().unwrap(),
        "{}",
        json!({"session_id":id,"hook_event_name":"SessionStart","source":source})
    )?;
    assert!(hook.wait()?.success());
    let fresh: serde_json::Value = serde_json::from_str(&fs::read_to_string(binding)?)?;
    assert_eq!(fresh["pid"], pid);
    assert_eq!(fresh["session_id"], id);
    Ok(())
}
pub(super) fn read_frame(words: &[&str], case: &str, home: &Path) {
    match words {
        ["pane", "read", "t", ..] => {
            println!("user@host ~ %");
        }
        ["pane", "read", "p", ..] if case == "question" => {
            question_frame(home);
        }
        ["pane", "read", "p", ..] if case == "resume" => {
            if home.join("draft").exists() {
                fs::write(home.join("read-draft"), "").unwrap();
                println!("───\n❯ draft\n───");
            } else {
                println!("───\n❯\n───");
            }
        }
        ["pane", "read", "p" | "n", ..] => {
            println!("{}", prompt(case));
        }
        _ => panic!("{words:?}"),
    }
}
