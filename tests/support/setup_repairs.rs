use super::*;
use serde_json::{Value, json};

#[test]
fn empty_claude_settings_accept_hooks() {
    let tmp = home();
    let root = tmp.path();
    let file = root.join(".claude/settings.json");
    fs::write(&file, "").unwrap();
    install(root);
    assert!(fs::read_to_string(file).unwrap().contains("orch guard"));
}

#[test]
fn linked_codex_hooks_keep_personal_entries() {
    let tmp = home();
    let root = tmp.path();
    let file = root.join(".codex/hooks.json");
    fs::create_dir(file.parent().unwrap()).unwrap();
    fs::write(root.join("personal"), r#"{"mine":true}"#).unwrap();
    symlink("../personal", &file).unwrap();
    install(root);
    install(root);
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("orch guard --codex")
    );
    remove(root);
    assert!(file.is_symlink());
    let text = fs::read_to_string(file).unwrap();
    assert!(text.contains("mine") && !text.contains("orch guard"));
}

#[test]
fn malformed_profiles_survive_uninstall() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    let files = [".codex/hooks.json", ".claude/settings.json"];
    for name in files {
        fs::write(root.join(name), "{").unwrap();
    }
    let output = remove(root);
    for name in files {
        assert!(output.contains(name), "{output}");
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "{");
    }
    assert!(!root.join(".local/bin/orch-signal").is_symlink());
}

#[test]
fn replaces_python_guards_across_profiles() {
    let tmp = home();
    let root = tmp.path();
    let work = root.join("work");
    fs::create_dir(&work).unwrap();
    fs::create_dir(root.join(".codex")).unwrap();
    let files = [
        ".claude/settings.json",
        "work/settings.json",
        ".codex/hooks.json",
    ];
    legacy_profiles(root, files);
    for _ in 0..2 {
        install(root);
        run(command(root, "setup").env("CLAUDE_CONFIG_DIR", &work));
    }
    for name in files {
        let text = fs::read_to_string(root.join(name)).unwrap();
        assert!(
            !text.contains("guard-bash.py") && text.matches("orch guard").count() == 1,
            "{text}"
        );
    }
    remove(root);
    for name in files {
        let text = fs::read_to_string(root.join(name)).unwrap();
        assert!(
            text.contains("mine.py") && !text.contains("orch guard"),
            "{text}"
        );
    }
}

#[test]
fn single_profile_record_uninstalls() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    let path = root.join(".orch/setup/install.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record["hooks"] = record
        .as_object_mut()
        .unwrap()
        .remove("profiles")
        .unwrap()
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .clone();
    fs::write(path, record.to_string()).unwrap();
    remove(root);
    assert!(
        !fs::read_to_string(root.join(".claude/settings.json"))
            .unwrap()
            .contains("orch guard")
    );
}

#[test]
fn linked_home_uninstalls_and_reinstalls() {
    let tmp = home();
    let root = tmp.path();
    fs::rename(root.join(".claude"), root.join("dotfiles")).unwrap();
    symlink("dotfiles", root.join(".claude")).unwrap();
    install(root);
    run(command(root, "uninstall").args(["--yes", "--delete-data"]));
    assert!(!root.join("dotfiles/.orch-links").is_symlink());
    install(root);
}

#[test]
fn retired_skills_in_manifest_are_removed() {
    let tmp = home();
    let root = tmp.path();
    let path = root.join(".agents/skills/todo-panel");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    symlink(
        root.join(".claude/ai-agent-orchestration/skills/todo-panel"),
        &path,
    )
    .unwrap();
    fs::write(root.join(".claude/.orch-links"), path.to_str().unwrap()).unwrap();
    install(root);
    remove(root);
    assert!(!path.is_symlink());
}

#[test]
fn interrupted_clone_ends_download_group() {
    for signal in ["INT", "TERM"] {
        let tmp = home();
        let root = tmp.path();
        let git = root.join("bin/git");
        fs::write(
            &git,
            r#"#!/bin/sh
if [ "$1" != clone ]; then exec /usr/bin/git "$@"; fi
echo $$ > "$HOME/pid"
kill -"$STOP" "$PPID"
exec sleep 5
"#,
        )
        .unwrap();
        fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();
        let result = command(root, "setup").env("STOP", signal).output().unwrap();
        assert!(!result.status.success());
        let pid = fs::read_to_string(root.join("pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let pid = rustix::process::Pid::from_raw(pid).unwrap();
        assert_stopped(pid, signal);
    }
}
fn assert_stopped(pid: rustix::process::Pid, signal: &str) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while rustix::process::test_kill_process(pid).is_ok() {
        assert!(std::time::Instant::now() < until, "{signal}");
        std::thread::yield_now();
    }
}

fn legacy_profiles(root: &Path, files: [&str; 3]) {
    for (name, cmd) in files.into_iter().zip([
        r#"python3 "$HOME/.claude/hooks/guard-bash.py""#.to_string(),
        "/usr/bin/env -i LANG=C python3.12 ~/.claude/hooks/guard-bash.py".into(),
        format!(
            "/usr/bin/python3 {}/.claude/hooks/guard-bash.py",
            root.display()
        ),
    ]) {
        let mut doc = json!({"hooks":{"PreToolUse":[{"matcher":"^Bash$","hooks":[{"type":"command","command":cmd},{"type":"command","command":"python3 mine.py"}]}]}});
        if name == files[0] {
            let group = json!({"matcher":"Bash","hooks":[{"type":"command","command":"ORCH_CONFIG=/config python3 ~/.claude/hooks/guard-bash.py"}]});
            doc["hooks"]["PreToolUse"]
                .as_array_mut()
                .unwrap()
                .push(group);
        }
        fs::write(root.join(name), doc.to_string()).unwrap();
    }
}
