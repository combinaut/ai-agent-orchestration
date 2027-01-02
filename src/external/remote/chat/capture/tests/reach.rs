use super::*;
use serde_json::json;
use std::fs;
use std::{
    os::unix::net::UnixListener,
    process::{Command, Stdio},
};

const SID: &str = "aa887766-1111-4000-8000-111111111111";

struct Session {
    pid: std::process::Child,
    path: std::path::PathBuf,
    record: std::path::PathBuf,
    listener: UnixListener,
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.pid.stdin.take());
        self.pid.wait().unwrap();
        fs::remove_file(&self.path).unwrap();
    }
}

fn register(paths: &Paths) -> Session {
    let child = Command::new("/bin/cat")
        .env_clear()
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let dir = format!("/tmp/cc-socks-{}", rustix::process::getuid().as_raw());
    fs::create_dir_all(&dir).unwrap();
    let path = std::path::PathBuf::from(dir).join(format!("{pid}.sock"));
    let socket = UnixListener::bind(&path).unwrap();
    let sessions = paths.claude.sessions();
    fs::create_dir_all(&sessions).unwrap();
    let record = sessions.join(format!("{pid}.json"));
    let started = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
    let session = json!({"pid":pid,"sessionId":SID,"startedAt":started,"messagingSocketPath":path});
    fs::write(&record, session.to_string()).unwrap();
    Session {
        pid: child,
        path,
        record,
        listener: socket,
    }
}

#[test]
fn unbound_session_and_exit_change_reach_on_an_unchanged_log() {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.path().into())).unwrap();
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    let root = home.path().canonicalize().unwrap();
    let dir = root.join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{SID}.jsonl")), "").unwrap();
    {
        let mut state = hub.lock().unwrap();
        let source = state.sources.get_mut("a1").unwrap();
        source.root = root;
        source.binding.session = SID.into();
    }
    let first = serde_json::to_value(hub.event(device).unwrap()).unwrap();
    assert!(first.get("can_send").is_none());
    let refresh = || {
        let (source, stamp) = hub.work().unwrap().logs.pop().unwrap();
        hub.refresh(Some(&paths), &source, stamp);
        hub.event(device).unwrap().can_send.unwrap()
    };
    let session = register(&paths);
    assert!(refresh());
    assert!(hub.work().unwrap().logs[0].1.is_some());
    fs::remove_file(&session.record).unwrap();
    assert!(!refresh());
}

#[test]
fn only_a_current_unambiguous_codex_target_has_a_route_without_registration() {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.path().into())).unwrap();
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    for (runtime, expected) in [(Runtime::Agy, false), (Runtime::Codex, true)] {
        let mut state = hub.lock().unwrap();
        let b = &mut state.sources.get_mut("a1").unwrap().binding;
        b.runtime = runtime;
        b.session = SID.into();
        drop(state);
        let (source, stamp) = hub.work().unwrap().logs.pop().unwrap();
        hub.refresh(Some(&paths), &source, stamp);
        assert_eq!(hub.event(device).unwrap().can_send, Some(expected));
    }
    hub.lock().unwrap().ambiguous.insert(1);
    assert_eq!(hub.event(device).unwrap().can_send, None);
    hub.lock().unwrap().ambiguous.clear();
    hub.lock()
        .unwrap()
        .sources
        .get_mut("a1")
        .unwrap()
        .binding
        .generation = 2;
    assert_eq!(hub.event(device).unwrap().can_send, None);
}

#[test]
fn recycled_process_and_changed_session_invalidate_the_route() {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.path().into())).unwrap();
    let session = register(&paths);
    let hub = Hub::default();
    add(&hub, 1, 1).unwrap();
    let mut binding = hub.work().unwrap().logs.pop().unwrap().0.binding;
    binding.session = SID.into();
    let original: serde_json::Value =
        serde_json::from_slice(&fs::read(&session.record).unwrap()).unwrap();
    let peer = hub.routes.route(&paths, &binding).unwrap().unwrap();
    for (key, value) in [
        ("startedAt", json!(1)),
        ("sessionId", json!("aa887766-1111-4000-8000-222222222222")),
        ("pid", json!(0)),
        ("messagingSocketPath", json!("wrong")),
    ] {
        let mut row = original.clone();
        row[key] = value;
        fs::write(&session.record, row.to_string()).unwrap();
        assert!(!peer.send(&paths, SID, 1));
        assert!(hub.routes.route(&paths, &binding).unwrap().is_none());
        let fresh = Hub::default().routes.route(&paths, &binding);
        assert!(!matches!(fresh, Ok(Some(_))));
    }
}

#[test]
fn claude_gets_one_user_frame_without_authentication_or_words() {
    use std::io::Read;
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.path().into())).unwrap();
    let session = register(&paths);
    let hub = Hub::default();
    add(&hub, 1, 1).unwrap();
    let mut binding = hub.work().unwrap().logs.pop().unwrap().0.binding;
    binding.session = SID.into();
    let peer = hub.routes.route(&paths, &binding).unwrap().unwrap();
    assert!(peer.send(&paths, SID, 2));
    session.listener.set_nonblocking(true).unwrap();
    let mut data = String::new();
    session
        .listener
        .accept()
        .unwrap()
        .0
        .read_to_string(&mut data)
        .unwrap();
    let frame: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(frame["type"], "user");
    let text = frame["message"]["content"].as_str().unwrap();
    assert_eq!(text.lines().nth(1).unwrap(), format!("orch inbox {SID}"));
    assert!(text.contains("(bell 2)"));
    assert!(text.contains(&format!(" remote take {SID}")));
}

#[test]
fn an_incomplete_record_leaves_a_cached_session_unknown() {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.path().into())).unwrap();
    let session = register(&paths);
    let hub = Hub::default();
    add(&hub, 1, 1).unwrap();
    let mut binding = hub.work().unwrap().logs.pop().unwrap().0.binding;
    binding.session = SID.into();
    let peer = hub.routes.route(&paths, &binding).unwrap().unwrap();
    for data in [b"".as_slice(), b"{", &vec![0; 65537]] {
        fs::write(&session.record, data).unwrap();
        assert!(hub.routes.route(&paths, &binding).is_err());
        assert!(!peer.send(&paths, SID, 1));
    }
}

#[test]
fn a_failed_scan_leaves_chat_reach_unknown() {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.path().into())).unwrap();
    fs::create_dir_all(paths.claude.root()).unwrap();
    fs::write(paths.claude.sessions(), "").unwrap();
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    let mut state = hub.lock().unwrap();
    state.sources.get_mut("a1").unwrap().binding.session = SID.into();
    drop(state);
    let (source, stamp) = hub.work().unwrap().logs.pop().unwrap();
    hub.refresh(Some(&paths), &source, stamp);
    assert_eq!(hub.event(device).unwrap().can_send, None);
}
