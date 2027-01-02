mod questions_tests;
mod read_only;

use super::*;
use crate::domain::remote::agents::{AgentState, AiFamily};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::Path,
    thread,
};

fn serve_one(listener: &UnixListener, snapshot: &Value, agent_list: Option<&Value>) -> bool {
    let Ok((mut stream, _)) = listener.accept() else {
        return false;
    };
    let mut line = String::new();
    let _ = BufReader::new(stream.try_clone().unwrap()).read_line(&mut line);
    let req: Value = serde_json::from_str(&line).unwrap_or_default();
    let result = match req["method"].as_str() {
        Some("session.snapshot") => json!({"snapshot": snapshot}),
        Some("pane.process_info") => snapshot["process"].clone(),
        Some("agent.list") => json!({"agents": agent_list.cloned().unwrap_or(json!([]))}),
        _ => json!({}),
    };
    let _ = writeln!(stream, "{}", json!({"id": req["id"], "result": result}));
    true
}

pub(super) fn fake_herdr(
    dir: &Path,
    snapshot: Value,
    agent_list: Option<Value>,
    replies: usize,
) -> (PathBuf, thread::JoinHandle<()>) {
    let sock = dir.join("herdr.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    let handle = thread::spawn(move || {
        let _ = (0..replies)
            .take_while(|_| serve_one(&listener, &snapshot, agent_list.as_ref()))
            .count();
    });
    (sock, handle)
}

pub(super) fn temp_paths(home: &Path) -> Paths {
    Paths::resolve(|k| (k == "HOME").then(|| home.as_os_str().to_owned())).unwrap()
}

fn seed_model_files(home: &Path, paths: &Paths) {
    let claude_dir = paths.claude.root().join("context-usage");
    fs::create_dir_all(&claude_dir).unwrap();
    fs::write(claude_dir.join("c-sid.model"), "claude-opus-4-6\n").unwrap();
    let gem_dir = home.join(".gemini/antigravity-cli/conversations");
    fs::create_dir_all(&gem_dir).unwrap();
    let db = rusqlite::Connection::open(gem_dir.join("g-sid.db")).unwrap();
    db.execute_batch(
        "CREATE TABLE gen_metadata(idx INTEGER,data BLOB);
         INSERT INTO gen_metadata VALUES(1,x'0a0caa01036167794a045202082a');",
    )
    .unwrap();
}

fn fixture_snapshot() -> (Value, Value) {
    let snap = json!({
        "workspaces": [
            {"workspace_id": "w-c", "label": "Coordinator"},
            {"workspace_id": "w-a", "label": "Harbor"},
            {"workspace_id": "w-g", "label": "dock", "tokens": {"owner": "w-a"}},
            {"workspace_id": "w-p", "label": "clover", "tokens": {"owner": "w-a"}}
        ],
        "panes": [
            {"workspace_id": "w-c", "pane_id": "p0", "tokens": {"role": "coordinator"}},
            {"workspace_id": "w-a", "pane_id": "p1", "tokens": {"role": "architect"}}
        ],
        "agents": [
            {"workspace_id": "w-c", "pane_id": "p0", "name": "Coordinator", "agent": "claude", "agent_status": "working", "tokens": {"role": "coordinator"}},
            {"workspace_id": "w-a", "pane_id": "p1", "name": "Architect::Harbor", "agent": "claude", "agent_status": "working", "tokens": {"role": "architect"}},
            {"workspace_id": "w-g", "pane_id": "p2", "name": "dock-tests", "agent": "agy", "agent_status": "done", "tokens": {}},
            {"workspace_id": "w-p", "pane_id": "p3", "name": "clover", "agent": "pi", "agent_status": "idle", "tokens": {}}
        ]
    });
    let list = json!([
        {"pane_id": "p0", "agent_session": {"value": "c-sid"}},
        {"pane_id": "p1", "agent_session": {"value": "missing-sid"}},
        {"pane_id": "p2", "agent_session": {"value": "g-sid"}},
        {"pane_id": "p3", "agent_session": {"value": "pi-sid"}}
    ]);
    (snap, list)
}

#[test]
fn collects_live_models_via_socket_and_never_uses_settings() {
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    seed_model_files(home.path(), &paths);
    let (snap, list) = fixture_snapshot();
    let (sock, handle) = fake_herdr(home.path(), snap, Some(list), 2);
    let result = Collector::new(&paths, sock).collect(1700).unwrap();
    handle.join().unwrap();
    let coord = result.coordinator.as_ref().unwrap();
    assert_eq!(
        (coord.model.as_deref(), coord.state),
        (Some("claude-opus-4-6"), AgentState::Working)
    );
    let group = &result.groups[0];
    assert_eq!(group.architect.as_ref().unwrap().model.as_deref(), None);
    assert_eq!(
        (&group.workers[0].family, group.workers[0].model.as_deref()),
        (&AiFamily::Gemini, Some("agy"))
    );
    assert_eq!(
        (&group.workers[1].family, group.workers[1].model.as_deref()),
        (&AiFamily::Pi, None)
    );
    assert!(!result.order_degraded);
}

#[test]
fn corrupt_order_file_falls_back_with_degraded_flag() {
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    let snap = json!({"workspaces": [], "panes": [], "agents": []});
    let (sock, handle) = fake_herdr(home.path(), snap, None, 1);
    let dir = paths.orch.state("sidebar");
    fs::create_dir_all(&dir).unwrap();
    let order = sidebar::order_path(&dir, &sock);
    fs::write(order, "{not-valid-json").unwrap();
    let result = Collector::new(&paths, sock).collect(1700).unwrap();
    handle.join().unwrap();
    assert!(result.order_degraded);
    assert_eq!(result.total_shown(), 0);
}

#[test]
fn empty_session_object_is_enriched_from_agent_list() {
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    seed_model_files(home.path(), &paths);
    let snap = json!({
        "workspaces": [{"workspace_id": "w1", "label": "Harbor"}],
        "panes": [],
        "agents": [
            {"workspace_id": "w1", "pane_id": "p0", "name": "a", "agent": "claude", "agent_status": "working", "agent_session": {"value": ""}, "tokens": {}},
            {"workspace_id": "w1", "pane_id": "p2", "name": "b", "agent": "agy", "agent_status": "working", "agent_session": {}, "tokens": {}}
        ]
    });
    let list = json!([
        {"pane_id": "p0", "agent_session": {"value": "c-sid"}},
        {"pane_id": "p2", "agent_session": {"value": "g-sid"}}
    ]);
    let (sock, handle) = fake_herdr(home.path(), snap, Some(list), 2);
    let result = Collector::new(&paths, sock).collect(1700).unwrap();
    handle.join().unwrap();
    assert_eq!(result.others[0].model.as_deref(), Some("claude-opus-4-6"));
    assert_eq!(result.others[1].model.as_deref(), Some("agy"));
}

#[test]
fn unreachable_socket_returns_error() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("no-herdr.sock");
    let err = Collector::new(&temp_paths(home.path()), missing).collect(1700);
    assert!(err.is_err());
}
