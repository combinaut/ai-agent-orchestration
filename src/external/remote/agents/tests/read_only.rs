use super::*;
use std::time::{Duration, SystemTime};

#[test]
fn missing_agents_array_returns_error() {
    let home = tempfile::tempdir().unwrap();
    let snap = json!({"workspaces": [], "panes": []});
    let (sock, handle) = fake_herdr(home.path(), snap, None, 1);
    let result = Collector::new(temp_paths(home.path()), sock).collect(1700);
    handle.join().unwrap();
    assert!(result.is_err());
}

fn tree_snapshot(root: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut entries: Vec<(PathBuf, u64, SystemTime)> = walkdir::WalkDir::new(root)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let m = e.metadata().unwrap();
            let rel = e.path().strip_prefix(root).unwrap().to_path_buf();
            (rel, m.len(), m.modified().unwrap())
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

fn seed_aged_question(paths: &Paths) -> PathBuf {
    let (pid, mark) = (std::process::id(), 1_700_000_000_000u64);
    fs::create_dir_all(paths.claude.sessions()).unwrap();
    let sess = json!({"sessionId": "s-idle", "startedAt": mark});
    fs::write(
        paths.claude.sessions().join(format!("{pid}.json")),
        sess.to_string(),
    )
    .unwrap();
    let qdir = paths.orch.state("questions");
    fs::create_dir_all(&qdir).unwrap();
    let qfile = qdir.join("p3.json");
    let body = json!({"pid": pid, "mark": mark, "session": "s-idle", "questions": ["Proceed?"]});
    fs::write(&qfile, body.to_string()).unwrap();
    let old = SystemTime::now() - Duration::from_secs(10);
    fs::OpenOptions::new()
        .write(true)
        .open(&qfile)
        .unwrap()
        .set_modified(old)
        .unwrap();
    qfile
}

#[test]
fn collect_is_read_only_with_aged_pending_question() {
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    let qfile = seed_aged_question(&paths);
    let snap = json!({
        "workspaces": [{"workspace_id": "w3", "label": "harbor"}],
        "panes": [],
        "agents": [{
            "workspace_id": "w3",
            "pane_id": "p3",
            "name": "harbor",
            "agent": "claude",
            "agent_status": "idle",
            "agent_session": {"value": "s-idle"},
            "tokens": {}
        }]
    });
    let before = tree_snapshot(home.path());
    let (sock, handle) = fake_herdr(home.path(), snap, None, 1);
    let result = Collector::new(paths, sock).collect(1700).unwrap();
    handle.join().unwrap();
    assert_eq!(result.others[0].state, AgentState::Waiting);
    assert!(qfile.exists());
    assert_eq!(tree_snapshot(home.path()), before);
}
