use super::*;
use crate::external::remote::folder::Folder;
use serde_json::json;
use std::fs;

const SID: &str = "aa887766-1111-4000-8000-111111111111";

fn register(paths: &Paths) -> std::path::PathBuf {
    let pid = std::process::id();
    let sessions = paths.claude.sessions();
    fs::create_dir_all(&sessions).unwrap();
    let record = sessions.join(format!("{pid}.json"));
    let session = json!({"sessionId":SID,"startedAt":1,"messagingSocketPath":"fake"});
    fs::write(&record, session.to_string()).unwrap();
    let peer = json!({"pid":pid,"session_id":SID,"socket":"fake","proc_start":1});
    let remote = Folder::open(paths.orch.state("remote")).unwrap();
    let peers = Folder::open(remote.path("peers")).unwrap();
    peers
        .replace(&format!("{SID}.json"), peer.to_string().as_bytes())
        .unwrap();
    record
}

#[test]
fn registration_and_exit_change_reach_on_an_unchanged_log() {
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
    let refresh = || {
        let (source, stamp) = hub.work().unwrap().logs.pop().unwrap();
        hub.refresh(Some(&paths), &source, stamp);
        hub.event(device).unwrap().can_send.unwrap()
    };
    assert!(!refresh());
    assert!(hub.work().unwrap().logs[0].1.is_some());
    let record = register(&paths);
    assert!(refresh());
    fs::remove_file(record).unwrap();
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
    assert_eq!(hub.event(device).unwrap().can_send, Some(false));
    hub.lock().unwrap().ambiguous.clear();
    hub.lock()
        .unwrap()
        .sources
        .get_mut("a1")
        .unwrap()
        .binding
        .generation = 2;
    assert_eq!(hub.event(device).unwrap().can_send, Some(false));
}
