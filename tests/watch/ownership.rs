use super::*;
use serde_json::json;

#[test]
fn review_reaches_architect_once() {
    review_delivery(true);
}

#[test]
fn review_falls_back_without_architect_binding() {
    review_delivery(false);
}

fn review_delivery(bound: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    peers(root);
    let bindings = root.join(".claude/coordinator/watchers/bindings");
    let architect = bindings.join("architect-w3.json");
    let coordinator = bindings.join("coordinator.json");
    let fallback = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
    fs::write(
        &coordinator,
        json!({"runtime":"codex","session_id":fallback}).to_string(),
    )
    .unwrap();
    fs::set_permissions(&coordinator, fs::Permissions::from_mode(0o600)).unwrap();
    let session = if bound {
        "00000000-1111-2222-3333-444444444444"
    } else {
        fs::remove_file(architect).unwrap();
        fallback
    };
    review_worker(root);
    run(root, "workers");
    run(root, "inbox");
    run(root, "inbox");
    assert_review_delivery(root, session);
}

fn assert_review_delivery(root: &Path, session: &str) {
    let feed = fs::read_to_string(root.join("coordinator-feed.log")).unwrap();
    assert!(
        feed.contains("WORKER REVIEW p1 owner=w3 waiting on review (start)"),
        "{feed}"
    );
    let messages = fs::read_to_string(root.join("messages")).unwrap();
    let db = Connection::open(root.join("state.db")).unwrap();
    let pending: i64 = db
        .query_row("SELECT count(*) FROM routes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(pending, 0);
    assert_eq!(messages.lines().count(), 1, "{messages}");
    let message = format!(
        "queue --thread {session} --message workers: WORKER REVIEW p1 owner=w3 waiting on review (start)"
    );
    assert!(messages.contains(&message), "{messages}");
}

fn review_worker(root: &Path) {
    fs::write(
        root.join("herdr"),
        r#"#!/bin/sh
case "$1" in
workspace) echo '{"result":{"workspaces":[{"workspace_id":"w4","tokens":{"owner":"w3"}}]}}';;
agent) echo '{"result":{"agents":[{"workspace_id":"w4","pane_id":"p1","cwd":".","agent_status":"done"}]}}';;
pane) echo '{"result":{"panes":[]}}';;
esac"#,
    )
    .unwrap();
    let review = json!([{
        "headRepositoryOwner": {"login":"acme"},
        "isDraft": false,
        "reviewRequests": [{"login":"human"}]
    }]);
    fs::write(root.join("page"), review.to_string()).unwrap();
}

#[test]
fn worker_branch_alert_reaches_tagged_architect_without_status_link() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    peers(root);
    let empty = json!({"nodes":[],"pageInfo":{"hasNextPage":false}});
    let mut search = empty.clone();
    for failed in [false, true] {
        if failed {
            search["nodes"] = json!([red_pull(&empty)]);
        }
        fs::write(
            root.join("page"),
            json!({"data":{"search":search}}).to_string(),
        )
        .unwrap();
        let out = watch(root, "pulls")
            .env("ORCH_PR_AUTHOR", "me")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    assert_eq!(
        fs::read_to_string(root.join("queries"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    let events = fs::read_to_string(root.join("pulls.alerts")).unwrap();
    assert!(events.contains("RED acme/jam#11 owner=w3"), "{events}");
    run(root, "inbox");
    let text = fs::read_to_string(root.join("messages")).unwrap();
    assert!(text.contains("RED acme/jam#11"), "{text}");
}

fn red_pull(empty: &serde_json::Value) -> serde_json::Value {
    let mut contexts = empty.clone();
    contexts["nodes"] = json!([{"name":"test","conclusion":"FAILURE"}]);
    json!({"id":"pr","number":11,"title":"rim","url":"url","state":"OPEN","headRefOid":"a",
        "repository":{"nameWithOwner":"acme/jam"},"headRepository":{"nameWithOwner":"acme/jam"},
        "headRefName":"rim","reviewThreads":empty,"latestReviews":empty,"latestOpinionatedReviews":empty,
        "reviews":{"nodes":[]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"FAILURE","contexts":contexts}}}]}})
}

fn peers(root: &Path) {
    for (name, body) in [
        (
            "herdr",
            r#"case "$1" in
workspace) echo '{"result":{"workspaces":[{"workspace_id":"w3","label":"Lemon"},{"workspace_id":"w4","tokens":{"owner":"w3"},"worktree":{"repo_root":"/repo","checkout_path":"/rim"}}]}}';;
pane) echo '{"result":{"panes":[]}}';;
agent) echo '{"result":{"agents":[{"workspace_id":"w3","name":"Architect::Lemon"}]}}';;
esac"#,
        ),
        (
            "git",
            r#"case "$*" in *symbolic-ref*) echo refs/heads/rim;; *) echo git@github.com:acme/jam.git;; esac"#,
        ),
        (
            "gh",
            r#"echo query >> "$HOME/queries"
 /bin/cat "$HOME/page""#,
        ),
    ] {
        sender(root, body);
        fs::rename(root.join("codex"), root.join(name)).unwrap();
    }
    sender(root, r#"echo "$*" >> "$HOME/messages""#);
    let bindings = root.join(".claude/coordinator/watchers/bindings");
    fs::create_dir_all(&bindings).unwrap();
    let path = bindings.join("architect-w3.json");
    fs::write(
        &path,
        r#"{"runtime":"codex","session_id":"00000000-1111-2222-3333-444444444444"}"#,
    )
    .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}
