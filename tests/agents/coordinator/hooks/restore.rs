use super::*;
use std::{
    io::Read,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
};
pub(in crate::coordinator) fn restored_chat() -> Result {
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
    UnixStream::connect(home.join("start-done"))?;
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
    let mut stream = loop {
        if let Ok((stream, _)) = listener.accept() {
            break stream;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    };
    stream.set_nonblocking(false)?;
    // On macOS a closed peer gives EINVAL here and the read cannot block.
    if let Err(error) = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        && error.kind() != std::io::ErrorKind::InvalidInput
    {
        return Err(error.into());
    }
    stream.read_to_string(&mut message)?;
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
