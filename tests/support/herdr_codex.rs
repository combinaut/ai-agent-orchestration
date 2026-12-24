use super::{Path, Server, Value, command, fs, prepare, run, setup_fixture, until};
use std::os::unix::fs::PermissionsExt;

const CODEX: &str = r#"#!/bin/sh
if [ "${1:-}" = "--version" ]; then
    echo "codex-cli 0.178.0"
    exit
fi
python3 -c '
import json, os, subprocess
with open(os.path.join(os.getenv("CODEX_HOME", os.path.join(os.environ["HOME"], ".codex")), "hooks.json")) as fp:
    settings = json.load(fp)
for group in settings["hooks"]["SessionStart"]:
    for hook in group["hooks"]:
        if "herdr-agent-state.sh" in hook["command"]:
            subprocess.run(hook["command"], shell=True, check=True, text=True, input=json.dumps({
                "hook_event_name": "SessionStart", "session_id": "fixture-herdr-codex", "source": "startup",
                "transcript_path": os.path.join(os.environ["HOME"], ".codex/sessions/rollout-fixture-herdr-codex.jsonl")
            }))
'
echo 'Codex fixture'
read -r unused
"#;

fn install(root: &Path, before: bool) {
    let codex = root.join("bin/codex");
    fs::write(&codex, CODEX).unwrap();
    fs::set_permissions(codex, fs::Permissions::from_mode(0o700)).unwrap();
    let dir = root.join(".codex");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("config.toml"), "model = 'fixture'").unwrap();
    if before {
        run(root, "herdr", &["integration", "install", "codex"]);
    }
    let applied = run(root, "orch", &["setup"]);
    assert_eq!(
        applied.contains("installed       Herdr Codex integration"),
        !before,
        "{applied}"
    );
    let config = fs::read_to_string(dir.join("config.toml")).unwrap();
    let hooks = fs::read_to_string(dir.join("hooks.json")).unwrap();
    assert!(
        config.contains("fixture") && config.contains("hooks = true"),
        "{config}"
    );
    assert_eq!(hooks.matches("herdr-agent-state.sh").count(), 1);
    assert!(dir.join("AGENTS.md").is_file());
    assert!(dir.join("rules/orch.rules").is_file());
    let repeat = run(root, "orch", &["setup"]);
    assert!(!repeat.contains("Herdr Codex integration"), "{repeat}");
    assert_eq!(fs::read_to_string(dir.join("config.toml")).unwrap(), config);
    assert_eq!(fs::read_to_string(dir.join("hooks.json")).unwrap(), hooks);
}

fn start(root: &Path) {
    let created: Value =
        serde_json::from_str(&run(root, "herdr", &["workspace", "create"])).unwrap();
    let pane = created["result"]["root_pane"]["pane_id"].as_str().unwrap();
    let workspace = created["result"]["root_pane"]["workspace_id"]
        .as_str()
        .unwrap();
    tag_worker(root, workspace);
    run(
        root,
        "herdr",
        &[
            "agent",
            "start",
            "hello-codex",
            "--kind",
            "codex",
            "--pane",
            pane,
        ],
    );
    until(|| {
        let out = command(root, "herdr")
            .args(["agent", "get", pane])
            .output()
            .unwrap();
        let row: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        row["result"]["agent"]["agent_session"]["value"] == "fixture-herdr-codex"
    });
}

fn tag_worker(root: &Path, workspace: &str) {
    run(
        root,
        "herdr",
        &[
            "workspace",
            "report-metadata",
            workspace,
            "--source",
            "orchestrate",
            "--token",
            "owner=fixture-owner",
        ],
    );
}

fn check_context(root: &Path) {
    let sessions = root.join(".codex/sessions");
    fs::create_dir(&sessions).unwrap();
    fs::write(sessions.join("rollout-fixture-herdr-codex.jsonl"), r#"{"type":"session_meta","payload":{"id":"fixture-herdr-codex"}}
{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"total_tokens":76543},"model_context_window":100000}}}"#).unwrap();
    let state = root.join("state");
    fs::create_dir(&state).unwrap();
    let out = command(root, "orch")
        .env("ORCH_WATCH_PREVIEW", "1")
        .args(["watch", "context", "--scan", "--state-dir"])
        .arg(&state)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let db = rusqlite::Connection::open(state.join("state.db")).unwrap();
    let data: String = db
        .query_row("SELECT data FROM scans WHERE mode='context'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let row: Value = serde_json::from_str(&data).unwrap();
    assert_eq!(
        row["before"]["fixture-herdr-codex"]["tokens"], 76543,
        "{row}"
    );
    assert!(
        row["active"]["fixture-herdr-codex"]
            .as_str()
            .unwrap()
            .contains("RECYCLE-WORKER-HARD")
    );
}

#[test]
#[ignore = "requires the checksum-verified Herdr release"]
fn setup_hook_reports_codex_usage_to_context_watcher() {
    for before in [false, true] {
        let home = setup_fixture::Home::new();
        let root = home.path();
        prepare(root);
        let _server = Server::start(root);
        install(root, before);
        start(root);
        check_context(root);
    }
}
