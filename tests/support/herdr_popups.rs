use super::{Path, Server, Value, fs, run, symlink, until};
use std::os::unix::fs::PermissionsExt;

fn record_exits(root: &Path) {
    let orch = root.join("bin/orch");
    fs::rename(&orch, root.join("bin/orch-real")).unwrap();
    fs::write(
        &orch,
        r#"#!/bin/sh
case "$*" in
  "todo --popup") name=todo ;;
  "popup settings") name=settings ;;
  "usage --popup") name=usage ;;
  *) exec "$HOME/bin/orch-real" "$@" ;;
esac
"$HOME/bin/orch-real" "$@"
status=$?
echo "$status" > "$HOME/$name.exit"
exit "$status"
"#,
    )
    .unwrap();
    fs::set_permissions(orch, fs::Permissions::from_mode(0o755)).unwrap();
}

// A second server hosts the client so prefix keys reach Herdr's key handler.
pub(super) fn check(root: &Path) {
    record_exits(root);
    let outer = root.join("outer");
    fs::create_dir_all(outer.join(".config/herdr")).unwrap();
    symlink(root.join("bin"), outer.join("bin")).unwrap();
    let _server = Server::start(&outer);
    run(
        root,
        "herdr",
        &["workspace", "create", "--focus", "--label", "SmokeTest"],
    );
    let pane = attach_client(root, &outer);
    exercise(root, &outer, &pane);
}

fn attach_client(root: &Path, outer: &Path) -> String {
    let created = run(outer, "herdr", &["workspace", "create", "--focus"]);
    let data: Value = serde_json::from_str(&created).unwrap();
    let pane = data["result"]["root_pane"]["pane_id"].as_str().unwrap();
    let attach = format!(
        "env -i HOME={0} TERM=xterm-256color HERDR_SOCKET_PATH={0}/.config/herdr/herdr.sock {0}/bin/herdr",
        shell_words::quote(root.to_str().unwrap())
    );
    run(outer, "herdr", &["pane", "run", pane, &attach]);
    pane.to_owned()
}

fn exercise(root: &Path, outer: &Path, pane: &str) {
    let read = || {
        run(
            outer,
            "herdr",
            &["pane", "read", pane, "--source", "visible"],
        )
    };
    until(|| read().contains("SmokeTest"));
    for (key, title, name, ready) in [
        ("t", "Your to-do", "todo", "esc close"),
        ("S", "Settings Orchestrator", "settings", "next section"),
        ("U", "AI usage", "usage", "esc close"),
    ] {
        run(outer, "herdr", &["pane", "send-keys", pane, "ctrl+b", key]);
        eprintln!("Opening {title}");
        until(|| {
            let frame = read();
            frame.contains(title) && frame.to_ascii_lowercase().contains(ready)
        });
        run(outer, "herdr", &["pane", "send-keys", pane, "esc"]);
        let exit = root.join(format!("{name}.exit"));
        until(|| {
            let frame = read();
            exit.exists() && frame.contains("SmokeTest") && !frame.contains(title)
        });
        assert_eq!(fs::read_to_string(exit).unwrap().trim(), "0", "{title}");
    }
}
