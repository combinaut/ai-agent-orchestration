use super::{Path, Server, Value, command, fs, prepare, run, setup_fixture, until};
use std::os::unix::fs::PermissionsExt;

const CLAUDE: &str = r#"#!/bin/sh
if [ "${1:-}" = "--version" ]; then
    echo "2.1.115 (Claude Code)"
    exit
fi
python3 -c '
import json, os, subprocess
with open(os.path.join(os.environ["CLAUDE_CONFIG_DIR"], "settings.json")) as fp:
    settings = json.load(fp)
for group in settings["hooks"]["SessionStart"]:
    for hook in group["hooks"]:
        if "herdr-agent-state.sh" in hook["command"]:
            subprocess.run(hook["command"], shell=True, check=True, text=True, input=json.dumps({
                "hook_event_name": "SessionStart", "session_id": "fixture-herdr-claude", "source": "startup"
            }))
'
echo 'Claude Code fixture'
read -r unused
"#;

fn agent_session(root: &Path, pane: &str) -> Option<String> {
    let output = command(root, "herdr")
        .args(["agent", "get", pane])
        .output()
        .unwrap();
    let json: Value = serde_json::from_slice(&output.stdout).ok()?;
    json["result"]["agent"]["agent_session"]["value"]
        .as_str()
        .map(str::to_owned)
}

#[test]
#[ignore = "requires the checksum-verified Herdr release"]
fn setup_hook_reports_a_claude_session_to_herdr() {
    let home = setup_fixture::Home::new();
    let root = home.path();
    prepare(root);
    let claude = root.join("bin/claude");
    fs::write(&claude, CLAUDE).unwrap();
    fs::set_permissions(claude, fs::Permissions::from_mode(0o700)).unwrap();
    let _server = Server::start(root);
    let plan = run(
        root,
        "orch",
        &["setup", "plan", "--source", env!("CARGO_MANIFEST_DIR")],
    );
    assert!(plan.contains("install\tHerdr Claude integration"), "{plan}");
    let applied = run(root, "orch", &["setup"]);
    assert!(
        applied.contains("installed       Herdr Claude integration"),
        "{applied}"
    );
    let created: Value =
        serde_json::from_str(&run(root, "herdr", &["workspace", "create"])).unwrap();
    let pane = created["result"]["root_pane"]["pane_id"].as_str().unwrap();
    run(root, "herdr", &["pane", "run", pane, "claude"]);
    until(|| agent_session(root, pane).as_deref() == Some("fixture-herdr-claude"));
}
