use super::{Server, prepare, run, setup_fixture, until};
use serde_json::Value;
use std::{env, fs, os::unix::fs::PermissionsExt, path::Path};

fn fake(root: &Path, name: &str, script: &str) {
    let path = root.join("bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn head_sha() -> String {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok();
    out.and_then(|o| String::from_utf8(o.stdout).ok())
        .map_or_else(|| "unknown".into(), |s| s.trim().to_owned())
}

fn save(dir: Option<&Path>, name: &str, text: &str) {
    if let Some(d) = dir {
        fs::create_dir_all(d).unwrap();
        let body = format!("# head {}\n{text}", head_sha());
        fs::write(d.join(name), body).unwrap();
    }
}

fn setup_fakes(root: &Path) {
    let log = root.join("bin/auth.log");
    let claude = format!(
        "case \"$*\" in\n  --version) echo 'claude 1.0'; exit 0;;\n  'auth status') [ -f \"$HOME/bin/claude.ok\" ] && exit 0 || exit 1;;\n  'auth login') echo \"Signing in: claude auth login\"; echo \"claude $*\" >> \"{}\"; touch \"$HOME/bin/claude.ok\"; exit 0;;\n  *) echo \"$@\" >> \"$HOME/prompts\"; printf 'Claude Code\\n❯ \\n? for shortcuts\\n'; read -r line;;\nesac",
        log.display()
    );
    let other = |cmd: &str, login_args: &str| {
        format!(
            "case \"$*\" in\n  --version) echo '{cmd} 1.0'; exit 0;;\n  *status) [ -f \"$HOME/bin/{cmd}.ok\" ] && exit 0 || exit 1;;\n  '{login_args}') echo \"Signing in: {cmd} {login_args}\"; echo \"{cmd} $*\" >> \"{}\"; touch \"$HOME/bin/{cmd}.ok\"; exit 0;;\n  *) exit 1;;\nesac",
            log.display()
        )
    };
    fake(root, "claude", &claude);
    fake(root, "codex", &other("codex", "login"));
    fake(root, "gh", &other("gh", "auth login"));
}

fn step_and_read(root: &Path, pane: &str, keys: &[&str], wait_for: &str) -> String {
    for k in keys {
        run(root, "herdr", &["pane", "send-keys", pane, k]);
    }
    let read = || {
        run(
            root,
            "herdr",
            &[
                "pane", "read", pane, "--source", "visible", "--format", "text",
            ],
        )
    };
    until(|| read().contains(wait_for));
    read()
}

fn wait_line(root: &Path, pane: &str, expected: &str) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let text = run(
            root,
            "herdr",
            &[
                "pane", "read", pane, "--source", "visible", "--format", "text",
            ],
        );
        if text.lines().any(|line| line.trim() == expected) {
            return text;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {expected:?}:\n{text}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn walk_models(root: &Path, pane: &str, dir: Option<&Path>) {
    let s1 = step_and_read(root, pane, &[], "Which AI tools");
    save(dir, "01-tools.txt", &s1);
    let s2 = step_and_read(root, pane, &["Enter"], "Coordinator model");
    save(dir, "02-coordinator-model-list.txt", &s2);
    let s3 = step_and_read(root, pane, &["Enter"], "Architect model");
    save(dir, "03-architect-model-list.txt", &s3);
    let s4 = step_and_read(root, pane, &["Down", "Enter"], "Codex worker model");
    save(dir, "04-codex-worker-list.txt", &s4);
    let s5 = step_and_read(
        root,
        pane,
        &["Down", "Down", "Down", "Down", "Enter"],
        "[  ]",
    );
    save(dir, "05-codex-worker-other-box.txt", &s5);
    let s6 = step_and_read(root, pane, &["Enter"], "current · default");
    save(dir, "06-codex-worker-other-empty-returned.txt", &s6);
    for k in ["Down", "Down", "Down", "Down", "Enter"] {
        run(root, "herdr", &["pane", "send-keys", pane, k]);
    }
    run(
        root,
        "herdr",
        &["pane", "send-text", pane, "custom-worker-1"],
    );
    let s5b = step_and_read(root, pane, &[], "custom-worker-1");
    save(dir, "05b-codex-worker-other-typed.txt", &s5b);
    let s7 = step_and_read(root, pane, &["Enter"], "Codex smart model");
    assert!(s7.contains("Codex worker model: custom-worker-1"), "{s7}");
    save(dir, "07-codex-smart-list.txt", &s7);
}

fn walk_install_and_rerun(root: &Path, pane: &str, dir: Option<&Path>) {
    let s8 = step_and_read(root, pane, &["Enter"], "PR author (GitHub login)");
    save(dir, "08-pr-author.txt", &s8);
    run(root, "herdr", &["pane", "send-text", pane, "tester"]);
    let s9 = step_and_read(root, pane, &["Enter"], "Herdr executable");
    save(dir, "09-herdr-bin.txt", &s9);
    let s10 = step_and_read(root, pane, &["Enter"], "Herdr socket");
    save(dir, "10-herdr-socket.txt", &s10);
    let s11 = step_and_read(root, pane, &["Enter"], "Enter  install");
    save(dir, "11-plan-first-run.txt", &s11);
    let s12 = step_and_read(root, pane, &["Enter"], "You're ready to go");
    assert!(s12.contains("Herdr reloaded · sidebar on"), "{s12}");
    assert!(
        s12.contains("GitHub: not signed in yet, the PR watchers need it"),
        "{s12}"
    );
    save(dir, "12-done-first-run.txt", &s12);
    run(root, "herdr", &["pane", "send-keys", pane, "Enter"]);
    let s13 = wait_line(root, pane, "walk-done");
    save(dir, "13-after-enter-start.txt", &s13);
    let agents = run(root, "herdr", &["agent", "list"]);
    save(dir, "13b-coordinator-started.txt", &agents);
    let auth_log = fs::read_to_string(root.join("bin/auth.log")).unwrap();
    assert!(
        auth_log.contains("claude auth login")
            && auth_log.contains("codex login")
            && auth_log.contains("gh auth login"),
        "{auth_log}"
    );
}

fn walk_rerun(root: &Path, pane: &str, dir: Option<&Path>) {
    run(
        root,
        "herdr",
        &[
            "pane",
            "run",
            pane,
            "PATH=\"$HOME/bin:$PATH\" $HOME/bin/orch setup; echo rerun-done",
        ],
    );
    step_and_read(root, pane, &[], "Which AI tools");
    let keys = ["Enter"; 8];
    let s14 = step_and_read(root, pane, &keys, "Enter  done");
    assert!(s14.contains("Everything is up to date"), "{s14}");
    save(dir, "14-rerun-plan-done.txt", &s14);
    let s15 = step_and_read(root, pane, &["Enter"], "You're ready to go");
    assert!(!s15.contains("Sidebar icons show"), "{s15}");
    assert!(s15.contains("Watchers can reach GitHub"), "{s15}");
    save(dir, "15-rerun-done.txt", &s15);
    run(root, "herdr", &["pane", "send-keys", pane, "Esc"]);
    wait_line(root, pane, "rerun-done");
}

#[test]
#[ignore = "requires the checksum-verified Herdr release"]
fn selfcheck_walk() {
    let home = setup_fixture::Home::new();
    let root = home.path();
    prepare(root);
    setup_fakes(root);
    let _server = Server::start(root);
    let out_dir = env::var_os("ORCH_SELFCHECK_DIR").map(std::path::PathBuf::from);
    let created = run(root, "herdr", &["workspace", "create", "--focus"]);
    let data: Value = serde_json::from_str(&created).unwrap();
    let pane = data["result"]["root_pane"]["pane_id"].as_str().unwrap();
    run(
        root,
        "herdr",
        &[
            "pane",
            "run",
            pane,
            "PATH=\"$HOME/bin:$PATH\" $HOME/bin/orch setup; echo walk-done",
        ],
    );
    walk_models(root, pane, out_dir.as_deref());
    walk_install_and_rerun(root, pane, out_dir.as_deref());
    walk_rerun(root, pane, out_dir.as_deref());
    removal::walk_remove(root, pane, out_dir.as_deref());
}

#[path = "herdr_removal.rs"]
mod removal;
