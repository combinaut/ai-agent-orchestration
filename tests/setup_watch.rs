//! Watcher configuration and exports in isolated homes.
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn run(root: &Path, mode: &str, config: &Path) {
    let out = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
        .env("ORCH_CONFIG", config)
        .env("ORCH_ALERT_ESCALATE_RATIO", "2")
        .env("HERDR_BIN_PATH", root.join("herdr"))
        .env("HERDR_ENV", "1")
        .args(["watch", mode, "--once", "--state-dir"])
        .arg(root)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}
fn stub(root: &Path, cmd: &str, script: &str) {
    let path = root.join(cmd);
    fs::write(&path, format!("#!/bin/sh\n{script}")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn recycle_event_in_context_json() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = root.join(".claude/context-usage");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("session-1.tokens"), "300000\n").unwrap();
    stub(
        root,
        "herdr",
        r#"echo '{"result":{"agents":[{"agent":"claude","name":"Architect::fixture","pane_id":"pane-1","agent_session":{"value":"session-1"}}],"workspaces":[]}}'"#,
    );
    let cfg = root.join("config");
    fs::write(&cfg, "recycle.tokens=300000").unwrap();
    run(root, "context", &cfg);
    let text = fs::read_to_string(root.join("context.json")).unwrap();
    let state: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        state["events"][0]["line"]
            .as_str()
            .unwrap()
            .contains("RECYCLE pane-1 Architect::fixture"),
        "{text}"
    );
}

#[test]
fn watcher_values_and_alert_override() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let cfg = root.join("custom config");
    fs::write(&cfg,"legacy.scans_max=3\nlegacy.reads_max=7\nheavy_slots.max=7\nalerts.digest_s=60\nalerts.quiet_s=1800\nalerts.escalate_ratio=3").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("ORCH_CONFIG", &cfg)
        .env("ORCH_ALERT_ESCALATE_RATIO", "2")
        .arg("settings")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    for pair in [
        "LEGACY_SCANS_MAX=3",
        "LEGACY_READS_MAX=7",
        "HEAVY_SLOTS_MAX=7",
        "ALERT_DIGEST_S=60",
        "ALERT_QUIET_S=1800",
        "ALERT_ESCALATE_RATIO=2",
    ] {
        assert!(text.contains(&format!("ORCH_{pair}")), "{text}");
    }
    run(root, "inbox", &cfg);
}

#[test]
fn audit_uses_author_from_config() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let cfg = root.join("custom config & <audit>.toml");
    fs::write(&cfg, "pr.author='mine'").unwrap();
    audit_repo(root);
    let listing = json!({"result":{"workspaces":[{"workspace_id":"w1","label":"x","worktree":{"checkout_path":root,"repo_root":root}}],"panes":[],"agents":[]}});
    stub(root, "herdr", &format!("echo '{listing}'"));
    let empty = json!({"nodes":[],"pageInfo":{"hasNextPage":false}});
    let pr = json!({"number":7,"id":"id","url":"url","title":"Fix menu","state":"OPEN","mergeable":"CONFLICTING","headRefOid":"abc","repository":{"nameWithOwner":"owner/product"},"commits":{"nodes":[{"commit":{"statusCheckRollup":null}}]},"latestReviews":empty,"latestOpinionatedReviews":empty,"reviewThreads":empty});
    let page = json!({"data":{"search":{"nodes":[pr],"pageInfo":{"hasNextPage":false}}}});
    stub(
        root,
        "gh",
        &format!("cat >> \"$HOME/queries\"\necho '{page}'"),
    );
    run(root, "audit", &cfg);
    let text = fs::read_to_string(root.join("audit.json")).unwrap();
    assert!(
        text.contains("CONFLICT owner/product#7") && text.contains("AUDIT BASELINE github"),
        "{text}"
    );
    let query = fs::read_to_string(root.join("queries")).unwrap();
    assert!(
        query.contains("author:mine") && query.contains("repo:owner/product"),
        "{query}"
    );
}

fn audit_repo(root: &Path) {
    for args in [
        &["init", "-q"][..],
        &[
            "remote",
            "add",
            "origin",
            "git@github.com:owner/product.git",
        ],
    ] {
        assert!(
            Command::new("git")
                .env_clear()
                .env("HOME", root)
                .env("PATH", "/usr/bin:/bin")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
}
