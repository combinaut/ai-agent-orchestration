mod partial;
mod recovery;
use super::*;
use crate::domain::remote::prs::{PrState, PrsStatus};
use crate::external::remote::reading::{heartbeat, setup_home};
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn write_pulls(paths: &Paths, body: &serde_json::Value) {
    let dir = paths.orch.state("watchers");
    write_json(&dir.join("pulls.json"), body);
    fs::write(dir.join("pulls.heartbeat"), b"").unwrap();
}

fn write_json(path: &Path, body: &serde_json::Value) {
    fs::write(path, serde_json::to_vec(body).unwrap()).unwrap();
}

fn write_gate(home: &Path, repo: &str, num: u64, head: &str, review_session: &str, defend: bool) {
    let dir = home
        .join(".claude/coordinator/gates")
        .join(repo)
        .join(num.to_string())
        .join(head);
    fs::create_dir_all(dir.join("reviews")).unwrap();
    write_json(
        &dir.join("author.json"),
        &json!({"authors": [{"kind": "claude", "session": "author-1"}], "head": head}),
    );
    write_json(
        &dir.join("reviews/PRR_1.json"),
        &json!({"kind": "codex", "session": review_session, "head": head, "event": "APPROVED"}),
    );
    if defend {
        write_json(
            &dir.join("defend.json"),
            &json!({"kind": "claude", "session": "author-1", "head": head}),
        );
    }
}

#[test]
fn collects_disk_prs_and_independent_gate_records_read_only() {
    let (root, paths) = setup_home();
    let head = "b".repeat(40);
    write_pulls(
        &paths,
        &json!({
            "before": {
                "prs": {
                    "example/shop#42": {
                        "title": "Fix checkout",
                        "head": head,
                        "base": "main",
                        "owner": "Harbor",
                        "lines": {"RED": "RED example/shop#42 [lint]"},
                        "check_failures": ["lint"]
                    }
                },
                "unreadable": []
            }
        }),
    );
    write_gate(root.path(), "example/shop", 42, &head, "reviewer-2", true);
    let watchers_dir = paths.orch.state("watchers");
    fs::set_permissions(&watchers_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let now = heartbeat(&watchers_dir.join("pulls.heartbeat")).unwrap() + 10;
    let snap = Readings::default().collect(&paths, &Values::default(), now);
    fs::set_permissions(&watchers_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(snap.status, PrsStatus::Live);
    assert_eq!(snap.items.len(), 1);
    assert_eq!(snap.items[0].state, PrState::ChecksFailing);
    let gate = snap.items[0].gate;
    assert_eq!((gate.review, gate.defense), (true, true));
}

#[test]
fn self_review_does_not_prove_independent_review_gate() {
    let (root, paths) = setup_home();
    let head = "c".repeat(40);
    write_pulls(
        &paths,
        &json!({
            "before": {
                "prs": {
                    "example/shop#9": {
                        "title": "Self review test",
                        "head": head,
                        "base": "main",
                        "lines": {}
                    }
                }
            }
        }),
    );
    write_gate(root.path(), "example/shop", 9, &head, "author-1", false);
    let now = heartbeat(&paths.orch.state("watchers").join("pulls.heartbeat")).unwrap();
    let snap = Readings::default().collect(&paths, &Values::default(), now);
    assert_eq!(snap.items[0].gate, PrGate::default());
}

#[test]
fn damaged_or_missing_configured_pulls_returns_error_not_empty() {
    let (_root, paths) = setup_home();
    let mut cfg = Values::default();
    cfg.insert("ORCH_PR_AUTHOR", "owner".into());
    let snap = Readings::default().collect(&paths, &cfg, 1000);
    assert!(matches!(snap.status, PrsStatus::Unavailable { .. }));

    let unconf = Readings::default().collect(&paths, &Values::default(), 1000);
    assert_eq!(unconf.status, PrsStatus::Unconfigured);

    fs::write(paths.orch.state("watchers").join("pulls.json"), "{broken").unwrap();
    let snap = Readings::default().collect(&paths, &cfg, 1000);
    assert!(matches!(snap.status, PrsStatus::Unavailable { .. }));
}

#[test]
fn expired_heartbeat_marks_snapshot_stale() {
    let (_root, paths) = setup_home();
    write_pulls(
        &paths,
        &json!({
            "before": {
                "prs": {
                    "example/shop#12": {
                        "title": "Old data",
                        "head": "d".repeat(40),
                        "base": "main",
                        "lines": {"APPROVED": "APPROVED example/shop#12"}
                    }
                },
                "unreadable": []
            }
        }),
    );
    let hb = heartbeat(&paths.orch.state("watchers").join("pulls.heartbeat")).unwrap();
    let snap = Readings::default().collect(&paths, &Values::default(), hb + 900);
    assert_eq!(snap.status, PrsStatus::Stale { last_ok_utc: hb });
}
