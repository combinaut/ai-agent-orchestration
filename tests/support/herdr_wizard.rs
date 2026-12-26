use super::{Path, Value, run, setup_tree, until};

pub(super) fn click_answer(root: &Path) {
    let created = run(root, "herdr", &["workspace", "create", "--focus"]);
    let data: Value = serde_json::from_str(&created).unwrap();
    let pane = data["result"]["root_pane"]["pane_id"].as_str().unwrap();
    let read = || {
        run(
            root,
            "herdr",
            &[
                "pane", "read", pane, "--source", "visible", "--format", "text",
            ],
        )
    };
    run(
        root,
        "herdr",
        &[
            "pane",
            "run",
            pane,
            "$HOME/bin/orch setup; echo wizard-closed-$?",
        ],
    );
    until(|| read().contains("Codex"));
    let screen = read();
    assert!(screen.contains("Which AI tools"), "{screen}");
    let click = answer_click(&screen);
    run(root, "herdr", &["pane", "send-text", pane, &click]);
    until(|| read().contains("[✔] Codex"));
    run(root, "herdr", &["pane", "send-keys", pane, "esc"]);
    until(|| read().contains("Stop setup?"));
    run(root, "herdr", &["pane", "send-keys", pane, "enter"]);
    until(|| read().lines().any(|line| line.trim() == "wizard-closed-1"));
}

fn answer_click(screen: &str) -> String {
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("Codex"))
        .unwrap();
    let x = line.split_once("Codex").unwrap().0.chars().count() + 4;
    let y = row + 1;
    format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m")
}

pub(super) fn repeat(root: &Path) {
    let runtime = [
        ".config/herdr/herdr-server.log",
        ".config/herdr/session.json",
        ".config/herdr/session.json.tmp",
        ".config/herdr/session-snapshots",
    ];
    let capture = || setup_tree::Tree::capture(root, true, &runtime);
    let before = capture();
    let plan = run(root, "orch", &["setup", "plan"]);
    assert_eq!(
        plan,
        "Background watchers were not registered because the home folder is not the account's own.\n"
    );
    run(root, "orch", &["setup"]);
    before.compare(&capture());
}

use super::{Server, assert_plugin_start, fail_start, order, prepare, setup_fixture};
use std::fs;
fn installed(root: &Path) {
    assert_plugin_start(root);
    assert!(!root.join(".orch/setup/journal/pending-sidebar").exists());
    assert!(order(root).with_extension("json").is_file());
    let renderer = order(root).with_extension("renderer");
    fs::write(&renderer, "").unwrap();
    let lease = fs::File::open(renderer).unwrap();
    until(|| lease.try_lock().is_ok());
}

#[test]
#[ignore = "requires the checksum-verified Herdr release"]
fn live_setup_and_retry() {
    for interrupt in [false, true] {
        let home = setup_fixture::Home::new();
        let root = home.path();
        prepare(root);
        let _server = Server::start(root);
        if interrupt {
            fail_start(root);
        } else {
            click_answer(root);
        }
        run(root, "orch", &["setup"]);
        if !interrupt {
            repeat(root);
            super::herdr_popups::check(root);
        }
        installed(root);
    }
}
