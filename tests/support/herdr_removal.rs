use super::{Path, run, save, step_and_read, wait_line};
pub(super) fn walk_remove(root: &Path, pane: &str, dir: Option<&Path>) {
    run(
        root,
        "herdr",
        &[
            "pane",
            "run",
            pane,
            "PATH=\"$HOME/bin:$PATH\" $HOME/bin/orch setup; echo stop-done",
        ],
    );
    step_and_read(root, pane, &[], "Which AI tools");
    let confirm = step_and_read(root, pane, &["Esc"], "Stop setup?");
    save(dir, "16-stop.txt", &confirm);
    step_and_read(root, pane, &["Esc"], "Which AI tools");
    step_and_read(root, pane, &["Esc"], "Stop setup?");
    run(root, "herdr", &["pane", "send-keys", pane, "Enter"]);
    wait_line(root, pane, "stop-done");
    let removed = run(root, "orch", &["uninstall", "--yes"]);
    save(dir, "17-uninstall.txt", &removed);
    assert!(root.join(".orch/settings.toml").exists());
    let plugins = run(root, "herdr", &["plugin", "list"]);
    assert!(!plugins.contains("combinaut."), "{plugins}");
    let config = std::fs::read_to_string(root.join(".config/herdr/config.toml")).unwrap();
    assert!(
        config.contains("onboarding = false") && !config.contains("combinaut."),
        "{config}"
    );
    let again = run(root, "orch", &["uninstall", "--yes"]);
    assert_eq!(again.trim(), "Nothing to uninstall.");
    save(dir, "18-uninstalled.txt", &again);
}
