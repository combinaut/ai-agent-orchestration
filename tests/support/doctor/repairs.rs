use super::{fs, home};
use std::{
    io::{Seek, Write},
    process::Command,
};

#[test]
fn doctor_repairs_missing_files_and_watchers() {
    let temp = home();
    let root = temp.path();

    prepare(root);
    let missing = [
        ".agents/skills/architect",
        ".codex/AGENTS.md",
        ".gemini/config/plugins/ai-agent-orchestration/hooks.json",
        ".claude/hooks/guard-bash-agy.py",
    ];
    for path in missing {
        fs::remove_file(root.join(path)).unwrap();
    }
    fs::remove_file(root.join("services")).unwrap();
    fs::remove_file(root.join(".local/bin/orch-signal")).unwrap();
    run(root);
    for path in missing {
        assert!(root.join(path).exists(), "{path}");
    }
    assert!(!root.join(".local/bin/orch-signal").exists());
    assert!(
        fs::read_to_string(root.join("services"))
            .unwrap()
            .contains("orch.coord-watcher-context")
    );
}

fn run(root: &std::path::Path) {
    let mut plan = tempfile::tempfile().unwrap();
    plan.write_all(br#"[["setup","gemini"],["setup","codex"],["setup","watchers"]]"#)
        .unwrap();
    plan.rewind().unwrap();
    let template = super::command(root, false, "none");
    let out = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .envs(template.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .arg("doctor-batch")
        .stdin(plan)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn prepare(root: &std::path::Path) {
    for tool in ["launchctl", "systemctl"] {
        fs::write(
            root.join("bin").join(tool),
            r#"#!/bin/sh
echo "$*" >> "$HOME/services"
case "$*" in print*|*is-active*|*is-enabled*) exit 1;; esac
exit 0
"#,
        )
        .unwrap();
    }
    fs::write(
        root.join(".claude/orchestration.toml"),
        "[watchers]\nservice=true\n[herdr]\nbin='/bin/herdr'\nsocket='/sock'\n[pr]\nauthor='me'\n",
    )
    .unwrap();
    let result = super::command(root, false, "none").output().unwrap();
    assert!(result.status.success(), "{result:?}");
}
