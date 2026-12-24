use super::super::claude;
use serde_json::json;
use std::{
    fs,
    io::Read,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
};

struct Socket(PathBuf);

impl Socket {
    fn listen(pid: u32) -> (Self, UnixListener) {
        let uid = rustix::process::getuid().as_raw();
        let dir = PathBuf::from(format!("/tmp/cc-socks-{uid}"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{pid}.sock"));
        let listener = UnixListener::bind(&path).unwrap();
        let socket = Self(path);
        listener.set_nonblocking(true).unwrap();
        (socket, listener)
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn receive(listener: &UnixListener) {
    let (mut stream, _) = listener.accept().unwrap();
    stream.set_nonblocking(true).unwrap();
    let mut frames = String::new();
    stream.read_to_string(&mut frames).unwrap();
    let frames: Vec<serde_json::Value> = frames
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(frames[0], json!({"type":"auth","token":"test-token"}));
    assert_eq!(
        frames[1]["message"]["content"],
        "<cross-session-message from-name=\"orch\">\ntest message\n</cross-session-message>"
    );
}

#[test]
fn native_send_and_doctor_require_the_live_process_mark() {
    let home = tempfile::tempdir().unwrap();
    let sessions = home.path().join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let pid = std::process::id();
    let (socket, listener) = Socket::listen(pid);
    let socket_path = socket.0.to_str().unwrap();
    let binding_path = home.path().join("binding.json");
    for (mut session, mark, valid) in [
        (json!({"procStart":"old","startedAt":2}), json!("old"), true),
        (json!({"startedAt":2}), json!(2), true),
        (json!({}), json!(null), false),
        (json!({"startedAt":3}), json!(2), false),
    ] {
        session["sessionId"] = json!("sid");
        session["messagingSocketPath"] = json!(socket_path);
        fs::write(sessions.join(format!("{pid}.json")), session.to_string()).unwrap();
        let binding = json!({"pid":pid,"session_id":"sid","socket":socket_path,"token":"test-token","proc_start":mark});
        fs::write(&binding_path, binding.to_string()).unwrap();
        fs::set_permissions(&binding_path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            crate::external::doctor::binding(home.path(), &binding_path).is_some(),
            valid
        );
        let result = claude(&sessions, &binding, "test message");
        assert_eq!(result.is_ok(), valid, "{result:?}");
        if valid {
            receive(&listener);
        } else {
            assert!(matches!(result, Err(crate::watchers::Error::Invalid(_))));
        }
    }
}
