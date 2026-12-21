//! Isolated paging through the shared GitHub client.
use std::{fs, os::unix::fs::PermissionsExt, process::Command};
#[test]
fn partial_page_retries_same_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fake(root);
    let result = watch(root).status().unwrap();
    assert!(result.success());
    let requests = fs::read_to_string(root.join("requests")).unwrap();
    let pages = requests.lines().collect::<Vec<_>>();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0], pages[1]);
    assert_ne!(pages[1], pages[2]);
}
fn fake(root: &std::path::Path) {
    let gh = root.join("gh");
    fs::write(
        &gh,
        r#"#!/bin/sh
/bin/cat >> "$HOME/requests"
echo >> "$HOME/requests"
if [ ! -e "$HOME/once" ]; then
  echo retry > "$HOME/once"
  echo '{"data":{"search":null},"errors":[{"message":"partial"}]}'
  exit 1
fi
echo '{"data":{"viewer":{"login":"me"},"search":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}'
"#,
    )
    .unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn deleted_review_does_not_block_merged_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    departure_reader(root);
    let db = seed_reviews(root, "repo:test/example");
    let output = watch(root).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("READFAIL departure deleted"));
    assert!(text.contains("Change (url): MERGED"));
    let state = checkpoint(&db);
    assert_eq!(state["seq"], 8);
    assert_eq!(state["active"]["id:deleted"], "1");
    assert!(state["active"]["id:merged"].is_null());
    assert_eq!(state["before"]["url"]["state"], "MERGED");
}

fn seed_reviews(root: &std::path::Path, scope: &str) -> rusqlite::Connection {
    use serde_json::json;
    let empty = json!({"nodes":[],"pageInfo":{"hasNextPage":false}});
    let page = json!({"data":{"node":{
        "id":"merged","url":"url","title":"Change","number":1,"state":"MERGED",
        "headRefOid":"abc","repository":{"nameWithOwner":"test/example"},
        "commits":{"nodes":[{"commit":{"statusCheckRollup":null}}]},
        "latestReviews":empty,"latestOpinionatedReviews":empty,"reviewThreads":empty
    }}});
    fs::write(root.join("node"), page.to_string()).unwrap();
    let db = rusqlite::Connection::open(root.join("state.db")).unwrap();
    db.execute_batch(include_str!("../src/external/watch/schema.sql"))
        .unwrap();
    let state = json!({"seq":7,"active":{format!("scope:{scope}"):"","id:deleted":"","id:merged":""},"since":{}});
    db.execute(
        "INSERT INTO scans VALUES('prs',?,?)",
        rusqlite::params![jiff::Timestamp::now().as_second(), state.to_string()],
    )
    .unwrap();
    db
}

fn departure_reader(root: &std::path::Path) {
    let gh = root.join("gh");
    fs::write(&gh, r#"#!/bin/sh
request=$(/bin/cat)
case "$request" in
  *'"id":"deleted"'*) echo '{"errors":[{"message":"Could not resolve to a node"}]}' ;;
  *'"id":"merged"'*) /bin/cat "$HOME/node" ;;
  *) echo '{"data":{"viewer":{"login":"me"},"search":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}' ;;
esac
"#).unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o700)).unwrap();
}

fn watch(root: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    command
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .args([
            "watch",
            "prs",
            "--scope",
            "repo:test/example",
            "--once",
            "--state-dir",
        ])
        .arg(root);
    command
}

#[test]
fn scope_change_keeps_sequence_and_skips_old_departures() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    departure_reader(root);
    let db = seed_reviews(root, "repo:other/repo");
    assert!(watch(root).status().unwrap().success());
    let state = checkpoint(&db);
    assert_eq!(state["seq"], 7);
    assert!(state["active"]["id:deleted"].is_null());
}

fn checkpoint(db: &rusqlite::Connection) -> serde_json::Value {
    let data: String = db
        .query_row("SELECT data FROM scans WHERE mode='prs'", [], |r| r.get(0))
        .unwrap();
    serde_json::from_str(&data).unwrap()
}
