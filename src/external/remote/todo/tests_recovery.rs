use super::*;
use serde_json::json;
use std::fs;

fn poll(cache: &mut Readings, paths: &Paths, live: Option<Live>, now: u64) -> TodoSnapshot {
    cache.collect(
        paths,
        Some((&Values::default(), NameFormat::default())),
        live,
        now,
    )
}

#[test]
fn outages_keep_last_rows_and_live_empty_clears_closed_workers() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("watchers");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("workers.json");
    let mut cache = Readings::default();
    let pane = json!({"pane_id":"p","name":"Runner","agent_status":"blocked"});
    let live = Live::read(&paths, &mut [pane]).unwrap();
    let first = poll(&mut cache, &paths, Some(live), 1);
    assert_eq!(first.stuck[0].title, "Runner");
    for now in 2..4 {
        let stale = poll(&mut cache, &paths, None, now);
        assert_eq!(stale.stuck, first.stuck);
        assert!(stale.failures.contains(&("Herdr", 2)));
    }
    fs::write(
        &path,
        r#"{"before":{"bad":{"s":{"pane":"p","state":"blocked"}}}}"#,
    )
    .unwrap();
    let empty = Live::read(&paths, &mut []).unwrap();
    let recovered = poll(&mut cache, &paths, Some(empty), 4);
    assert_eq!(recovered.total_count(), 0);
    assert!(!recovered.is_stale());
}

fn write_question(paths: &Paths) -> u32 {
    let q = paths.orch.state("questions");
    fs::create_dir_all(&q).unwrap();
    let pid = std::process::id();
    fs::create_dir_all(paths.claude.sessions()).unwrap();
    fs::write(
        paths.claude.sessions().join(format!("{pid}.json")),
        r#"{"sessionId":"x","startedAt":10}"#,
    )
    .unwrap();
    let record = json!({"session":"x","pid":pid,"mark":10,"questions":["Proceed?"]});
    fs::write(q.join("p0.json"), record.to_string()).unwrap();
    pid
}

#[test]
fn one_question_per_pane_across_live_and_published_rows() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    fs::create_dir_all(&dir).unwrap();
    let pid = write_question(&paths);
    let mut cache = Readings::default();
    let agent = json!({"workspace_id":"w0","pane_id":"p0","agent":"claude","name":"Lime0","agent_status":"blocked"});
    for raw in [
        "",
        "## workspace-w0.md\n- Enter to answer in the pane: Proceed? -> Lime0\n",
    ] {
        fs::write(dir.join("user-todo.md"), raw).unwrap();
        let live = Live::read(&paths, &mut [agent.clone()]).unwrap();
        let snap = poll(&mut cache, &paths, Some(live), 5);
        assert_eq!(snap.total_count(), 1);
        assert_eq!(snap.questions[0].title, "Proceed?");
    }
    fs::write(dir.join("user-todo.md"), "").unwrap();
    fs::write(paths.claude.sessions().join(format!("{pid}.json")), "{").unwrap();
    let live = Live::read(&paths, &mut [agent]).unwrap();
    let snap = poll(&mut cache, &paths, Some(live), 6);
    assert_eq!(snap.failures, [("Pane questions", 6)]);
    assert_eq!(snap.questions[0].title, "Proceed?");
    let mut closed = Live::read(&paths, &mut []).unwrap();
    closed.questions = None;
    let snap = poll(&mut cache, &paths, Some(closed), 7);
    assert_eq!(snap.total_count(), 0);
}

#[test]
fn failed_waits_retain_last_good_while_agents_change() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    fs::create_dir_all(&dir).unwrap();
    let output = dir.join("user-todo.md");
    fs::write(&output, "## Harbor\n- Wait\n").unwrap();
    let mut cache = Readings::default();
    poll(
        &mut cache,
        &paths,
        Some(Live::read(&paths, &mut []).unwrap()),
        1,
    );
    fs::write(&output, "## Harbor\ntruncated").unwrap();
    let pane = json!({"pane_id":"p","name":"Runner","agent_status":"error"});
    let live = Live::read(&paths, &mut [pane]).unwrap();
    let snap = poll(&mut cache, &paths, Some(live), 2);
    assert_eq!(snap.questions[0].title, "Wait");
    assert_eq!(snap.stuck[0].title, "Runner");
    assert_eq!(snap.failures, [("To-do files", 2)]);
}

#[test]
fn damaged_sources_are_named_and_recover_independently() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let queue = queue_dir(&paths);
    let workers = paths.orch.state("watchers");
    let questions = paths.orch.state("questions");
    for dir in [&queue, &workers, &questions] {
        fs::create_dir_all(dir).unwrap();
    }
    let agent = json!({"agent":"claude","pane_id":"p0","name":"Runner","agent_status":"error"});
    let mut cache = Readings::default();
    for (path, name) in [
        (queue.join("a.json"), "Answer queue"),
        (workers.join("workers.json"), "Worker status"),
        (questions.join("p0.json"), "Pane questions"),
    ] {
        fs::write(&path, "{").unwrap();
        let live = Live::read(&paths, &mut [agent.clone()]).unwrap();
        let snap = poll(&mut cache, &paths, Some(live), 1);
        assert_eq!(snap.failures, [(name, 1)]);
        assert_eq!(snap.total_count(), 1);
        fs::remove_file(path).unwrap();
        let live = Live::read(&paths, &mut [agent.clone()]).unwrap();
        assert!(!poll(&mut cache, &paths, Some(live), 2).is_stale());
    }
}

#[test]
fn only_canonical_pulls_get_links() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    fs::create_dir_all(&dir).unwrap();
    let raw = "## Harbor.md\n- Link -> https://example.org/team/repo/pull/1\n- Issue -> github.com/a/b/issues/3\n- PR -> github.com/a/b/pull/8\n";
    fs::write(dir.join("user-todo.md"), raw).unwrap();
    let snap = poll(&mut Readings::default(), &paths, None, 1);
    assert_eq!(snap.merges.len(), 1);
    assert_eq!(snap.merges[0].title, "PR");
    assert_eq!(snap.questions.len(), 2);
}

#[test]
fn missing_roster_hides_worker_owner_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("watchers");
    fs::create_dir_all(&dir).unwrap();
    let wait = json!({"row":{"pane_id":"a"},"since":1,"stage":1,"owner":"private-workspace"});
    fs::write(
        dir.join("workers.json"),
        json!({"before":{"waiting":{"a":wait}}}).to_string(),
    )
    .unwrap();
    let snap = poll(&mut Readings::default(), &paths, None, 1);
    assert_eq!(snap.stuck[0].owner, "Owner unavailable");
}
