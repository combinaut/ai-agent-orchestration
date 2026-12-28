use super::*;

#[test]
fn doctor_repairs_regular_and_linked_instructions() {
    for linked in [false, true] {
        let temp = home();
        let root = &temp.path().canonicalize().unwrap();
        install(root);
        let claude = stale_rule(root, ".claude/CLAUDE.md", linked);
        let codex = stale_rule(root, ".codex/AGENTS.md", linked);
        let before = checks(root);
        assert_eq!(before["Claude rules"]["ok"], false, "{before}");
        assert_eq!(before["Codex AGENTS.md"]["ok"], false, "{before}");
        let log = repair_rules(root);
        let actions: Vec<_> = log.lines().filter(|line| line.contains('\t')).collect();
        assert_eq!(
            actions,
            [
                format!("backup\t{}", claude.display()),
                format!("write\t{}", claude.display()),
                format!("backup\t{}", codex.display()),
                format!("write\t{}", codex.display()),
            ]
        );
        check_rule(root, ".claude/CLAUDE.md", &claude, linked);
        check_rule(root, ".codex/AGENTS.md", &codex, linked);
        let after = checks(root);
        assert!(after["Claude rules"].is_null(), "{after}");
        assert!(after["Codex AGENTS.md"].is_null(), "{after}");
        assert_eq!(after["Codex rules"]["ok"], true, "{after}");
    }
}

fn repair_rules(root: &Path) -> String {
    let mut plan = tempfile::tempfile().unwrap();
    plan.write_all(br#"[["setup","claude"],["setup","codex"]]"#)
        .unwrap();
    plan.rewind().unwrap();
    let mut cmd = Command::new(root.join(".local/bin/orch"));
    let out = setup_command::configure(&mut cmd, root, "none")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .arg("doctor-batch")
        .stdin(plan)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn stale_rule(root: &Path, name: &str, linked: bool) -> std::path::PathBuf {
    let file = root.join(name);
    let target = if linked {
        let target = root.join(file.file_name().unwrap());
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&target, &file).unwrap();
        target
    } else {
        file
    };
    fs::write(&target, "personal instructions\n").unwrap();
    target
}

fn check_rule(root: &Path, name: &str, target: &Path, linked: bool) {
    let file = root.join(name);
    assert_eq!(file.is_symlink(), linked);
    if linked {
        assert_eq!(fs::read_link(&file).unwrap(), target);
    }
    assert!(
        fs::read_to_string(file)
            .unwrap()
            .starts_with("personal instructions\n")
    );
    let relative = target.strip_prefix(root.join(".claude")).map_or_else(
        |_| Path::new("home").join(target.strip_prefix(root).unwrap()),
        Path::to_path_buf,
    );
    let copies = fs::read_dir(root.join(".orch/setup/backups"))
        .unwrap()
        .filter_map(|dir| fs::read_to_string(dir.unwrap().path().join(&relative)).ok())
        .filter(|text| text == "personal instructions\n")
        .count();
    assert_eq!(copies, 1, "{name}");
}

#[test]
fn doctor_repairs_links_and_merged_hooks() {
    let temp = home();
    let root = temp.path();
    prepare(root);
    let link = root.join(".local/bin/orch-signal");
    let settings = root.join(".claude/settings.json");
    fs::remove_file(&link).unwrap();
    fs::write(&settings, r#"{"personal":true}"#).unwrap();
    batch(root, br#"[["setup","links"],["setup","hooks"]]"#);
    assert!(link.is_symlink());
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert_eq!(doc["personal"], true);
    assert!(doc["hooks"]["PreToolUse"].is_array());
}
