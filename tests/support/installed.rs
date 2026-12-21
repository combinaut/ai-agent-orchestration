use super::*;
use std::{io::Write, os::unix::fs::symlink};

const AGY: &str = ".gemini/config/plugins/ai-agent-orchestration";

fn helpers(root: &Path, repo: &Path) {
    for name in [
        "github-write",
        "heavy-slot",
        "orch-agents",
        "orch-doctor",
        "orch-pane-title",
        "orch-settings",
        "orch-sweep",
        "orch-sweep-record",
        "orch-usage",
        "orch-signal",
        "orch-signal-agy",
    ] {
        let path = root.join(".local/bin").join(name);
        assert_eq!(fs::read_link(&path).unwrap(), repo.join(name));
        assert!(path.is_file());
    }
    for dir in ["slots", "bindings", "watchers", "context-usage"] {
        assert!(root.join(".orch/state").join(dir).is_dir());
    }
    coordinator(root);
}
fn coordinator(root: &Path) {
    let coord = root.join(".claude/coordinator");
    for file in [
        "legacy-map.sh",
        "legacy-scan.sh",
        "watchers/coord-audit-watch.sh",
    ] {
        let path = coord.join(file);
        assert!(path.is_symlink() && path.is_file());
        assert_ne!(path.metadata().unwrap().permissions().mode() & 0o111, 0);
    }
    assert!(!coord.join("watchers/fixtures/answers.json").is_symlink());
    assert!(!coord.join("watchers/coord-run.sh").is_symlink());
}

fn skills(root: &Path, repo: &Path) {
    for name in [
        "finalize-sweep",
        "finalize-change-footprint",
        "finalize-code-comments",
        "pr-defend",
        "todo-panel",
    ] {
        skill(root, repo, name);
    }
    let plugin = root.join(AGY);
    for dir in fs::read_dir(repo.join("skills")).unwrap() {
        let src = dir.unwrap().path();
        if src.is_dir() {
            let dest = plugin.join("skills").join(src.file_name().unwrap());
            assert_eq!(fs::read_link(dest).unwrap(), src);
        }
    }
    assert_eq!(
        fs::read_link(plugin.join("plugin.json")).unwrap(),
        repo.join("snippets/agy-plugin.json")
    );
    assert_eq!(
        fs::read_link(plugin.join("rules/AGENTS.md")).unwrap(),
        root.join(".claude/CLAUDE.md")
    );
    let text = fs::read_to_string(plugin.join("rules/claude-always.md")).unwrap();
    assert!(text.contains("trigger: always_on") && text.contains("@[always.md]"));
    assert!(!plugin.join("rules/orch-agy-sandbox.md").exists());
}
fn skill(root: &Path, repo: &Path, name: &str) {
    for dest in [".claude", ".agents"] {
        let path = root.join(dest).join("skills").join(name);
        assert_eq!(
            fs::read_link(&path).unwrap(),
            repo.join("skills").join(name)
        );
        let body = fs::read_to_string(path.join("SKILL.md")).unwrap();
        assert!(body.lines().any(|s| s == format!("name: {name}")));
    }
}

fn stale(root: &Path, repo: &Path) -> Vec<std::path::PathBuf> {
    let mut manifest = fs::OpenOptions::new()
        .append(true)
        .open(root.join(".orch/setup/links"))
        .unwrap();
    let mut paths = vec![];
    for name in [
        "watchers/coord-run.sh",
        "monitors/retired-monitor.sh",
        "watchers/fixtures/answers.json",
    ] {
        let path = root.join(".claude/coordinator").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(repo.join("coordinator").join(name), &path).unwrap();
        writeln!(manifest, "{}", path.display()).unwrap();
        paths.push(path);
    }
    paths
}

fn steps(text: &str) {
    let names = [
        "Link shared files",
        "Update settings",
        "Set up the environment",
        "Set up background services",
        "Update agent rules",
    ];
    let mut expected = names.map(|s| format!("@step plan {s}")).to_vec();
    for name in names {
        expected.extend([
            format!("@step running {name}"),
            format!("@step done {name}"),
        ]);
    }
    assert_eq!(
        text.lines()
            .filter(|s| s.starts_with("@step "))
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn install_and_refresh_only_links() {
    let tmp = home();
    let root = tmp.path().canonicalize().unwrap();
    let repo = root.join(".orch/releases").join(env!("CARGO_PKG_VERSION"));
    let permissions = root.join(".gemini/antigravity-cli/settings.json");
    let rule = root.join(".claude/rules/always.md");
    fs::create_dir_all(permissions.parent().unwrap()).unwrap();
    fs::create_dir_all(rule.parent().unwrap()).unwrap();
    let mine = r#"{"permissions":{"allow":["command(mise)"],"deny":["command(git clean)"]}}"#;
    fs::write(&permissions, mine).unwrap();
    fs::write(&rule, "personal rule").unwrap();
    let first = command(&root, false, "none").output().unwrap();
    assert!(first.status.success(), "{first:?}");
    let text = String::from_utf8(first.stdout).unwrap();
    steps(&text);
    assert!(
        text.contains("open a new shell")
            && text.contains("export PATH=\"$HOME/.local/bin:$PATH\"")
    );
    assert_eq!(fs::read_to_string(permissions).unwrap(), mine);
    helpers(&root, &repo);
    skills(&root, &repo);
    let saved = text
        .lines()
        .find(|s| s.starts_with("backed up") && s.contains("statusline-command.sh"))
        .unwrap();
    assert_eq!(
        fs::read_to_string(saved.split_once(" -> ").unwrap().1).unwrap(),
        "original"
    );
    fs::remove_file(rule).unwrap();
    refresh(&root, &repo);
}

fn refresh(root: &Path, repo: &Path) {
    let settings = root.join(".claude/settings.json");
    let before = fs::read(&settings).unwrap();
    let paths = stale(root, repo);
    let local = root.join(".claude/coordinator/watchers/local.json");
    symlink(
        repo.join("coordinator/watchers/fixtures/answers.json"),
        &local,
    )
    .unwrap();
    let link = root.join(".local/bin/orch-settings");
    fs::remove_file(&link).unwrap();
    let output = command(root, false, "none")
        .args(["--links-only", "--env", "herdr"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(link.is_symlink() && local.is_symlink());
    assert!(!root.join(AGY).join("rules/claude-always.md").exists());
    assert!(paths.iter().all(|p| !p.is_symlink()));
    assert_eq!(fs::read(settings).unwrap(), before);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("removed stale") && !text.contains("@step "));
    assert!(!text.contains("registered"));
}
