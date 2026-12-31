use super::*;
use std::time::{Duration, SystemTime};

#[test]
fn damaged_agents_answers_return_error() {
    let cases = [
        json!({"workspaces": [], "panes": []}),
        json!({"workspaces": [], "panes": [], "agents": null}),
        json!({"workspaces": [], "panes": [], "agents": [null]}),
        json!({"workspaces": [], "panes": [], "agents": [42]}),
        json!({"workspaces": [], "panes": [], "agents": [{}]}),
        json!({"workspaces": [], "panes": [], "agents": [{"name": "no-pane"}]}),
        json!({"workspaces": [], "panes": [], "agents": [{"pane_id": ""}]}),
        json!({"workspaces": [], "panes": [], "agents": [{"pane_id": "   "}]}),
        json!({"workspaces": [], "panes": [], "agents": [{"pane_id": 123}]}),
    ];
    for snap in cases {
        let home = tempfile::tempdir().unwrap();
        let (sock, handle) = fake_herdr(home.path(), snap.clone(), None, 1);
        let result = Collector::new(temp_paths(home.path()), sock).collect(1700);
        handle.join().unwrap();
        assert!(result.is_err(), "expected error for {snap}");
    }
    let home = tempfile::tempdir().unwrap();
    let empty = json!({"workspaces": [], "panes": [], "agents": []});
    let (sock, handle) = fake_herdr(home.path(), empty, None, 1);
    let result = Collector::new(temp_paths(home.path()), sock).collect(1700);
    handle.join().unwrap();
    assert_eq!(result.unwrap().total_shown(), 0);
}

#[test]
fn damaged_answer_retains_last_good_as_stale_and_recovers_on_next_valid_poll() {
    let home = tempfile::tempdir().unwrap();
    let good = json!({
        "workspaces": [{"workspace_id": "w1", "label": "Harbor"}],
        "panes": [],
        "agents": [{"workspace_id": "w1", "pane_id": "p1", "name": "fix/reader", "agent": "claude", "agent_status": "working", "agent_session": {"value": "s1"}, "tokens": {}}]
    });
    let bad = json!({"workspaces": [], "panes": [], "agents": [null]});
    let sock = home.path().join("herdr.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    let replies = [good.clone(), bad, good];
    let handle = thread::spawn(move || {
        for snap in replies {
            assert!(serve_one(&listener, &snap, None));
        }
    });
    let collector = Collector::new(temp_paths(home.path()), sock);
    let first = collector.collect(1000).unwrap();
    assert_eq!(first.others[0].name, "fix/reader");
    assert!(collector.collect(1010).is_err());
    let stale = crate::domain::remote::agents::mark_stale(&first, 1010);
    assert_eq!(
        stale.status,
        crate::domain::remote::agents::SourceStatus::Stale { last_ok_utc: 1000 }
    );
    assert_eq!(stale.others[0].name, "fix/reader");
    let recovered = collector.collect(1020).unwrap();
    handle.join().unwrap();
    assert_eq!(
        recovered.status,
        crate::domain::remote::agents::SourceStatus::Live
    );
    assert_eq!(recovered.others[0].name, "fix/reader");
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

pub(super) fn seed_aged_question(paths: &Paths) -> PathBuf {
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

fn stuck_roster() -> serde_json::Value {
    json!({
        "panes":[],
        "workspaces":[{"workspace_id":"w1","label":"Harbor"},{"workspace_id":"w2","label":"dock-tests"},{"workspace_id":"w3","label":"Library"}],
        "agents":[
            {"workspace_id":"w1","pane_id":"a","agent_status":"working","tokens":{"role":"architect"}},
            {"workspace_id":"w3","pane_id":"d","agent_status":"blocked","name":"Docs"},
            {"workspace_id":"w2","pane_id":"b","agent_status":"blocked","tokens":{"role":"worker","owner":"w1"}},
            {"workspace_id":"w2","pane_id":"c","agent_status":"idle","name":"Lint"}
        ]
    })
}

#[test]
fn stuck_workers_use_roster_names_and_owner_labels() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let dir = paths.orch.state("watchers");
    fs::create_dir_all(&dir).unwrap();
    let wait = json!({"row":{"pane_id":"c"},"since":1,"stage":1,"owner":"w1"});
    fs::write(
        dir.join("workers.json"),
        json!({"before":{"waiting":{"c":wait}}}).to_string(),
    )
    .unwrap();
    let (socket, server) = fake_herdr(tmp.path(), stuck_roster(), None, 1);
    let (_, live) = Collector::new(temp_paths(tmp.path()), socket)
        .collect_with_raw(10, &mut 0)
        .unwrap();
    server.join().unwrap();
    let mut cache = crate::external::remote::todo::Readings::default();
    let snap = cache.collect(
        &paths,
        Some((
            &crate::domain::settings::Values::new(),
            crate::domain::agents::name_format::NameFormat::default(),
        )),
        Some(live),
        10,
    );
    assert_eq!(snap.stuck[1].title, "dock-tests");
    assert_eq!(snap.stuck[2].title, "Lint");
    assert_eq!(snap.stuck[0].owner, "Library");
    assert!(snap.stuck[1..].iter().all(|row| row.owner == "Harbor"));
}
