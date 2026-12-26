use super::{checks, fs, home, install};
use std::os::unix::fs::symlink;

#[test]
fn doctor_accepts_shared_instructions() {
    let temp = home();
    let root = temp.path();
    install(root);
    let codex = root.join(".codex/AGENTS.md");
    for target in [".claude/CLAUDE.md", ".claude/rules/personal.md"] {
        fs::remove_file(&codex).unwrap();
        let target = root.join(target);
        if !target.exists() {
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, "personal").unwrap();
        }
        symlink(target, &codex).unwrap();
        let data = checks(root);
        assert!(data["Codex AGENTS.md"].is_null(), "{data}");
        assert_eq!(data["Codex rules"]["ok"], true, "{data}");
    }
}

#[test]
fn doctor_reports_invalid_agents_once() {
    let temp = home();
    let root = temp.path();
    install(root);
    let codex = root.join(".codex/AGENTS.md");
    let text = fs::read_to_string(&codex).unwrap();
    fs::write(&codex, text.replace("<!-- orchestration-rules:end -->", "")).unwrap();
    for dangling in [false, true] {
        if dangling {
            fs::remove_file(&codex).unwrap();
            symlink("missing", &codex).unwrap();
        }
        let data = checks(root);
        assert_eq!(data["Codex AGENTS.md"]["ok"], false, "{data}");
        assert!(data["Codex rules"].is_null(), "{data}");
    }
}
