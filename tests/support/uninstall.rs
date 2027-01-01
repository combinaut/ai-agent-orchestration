use super::{Command, Path, fs, home, install};
use std::{io::Write, process::Stdio};

#[test]
fn direct_install_removes_its_binary() {
    let tmp = home();
    let root = tmp.path();
    let exe = root.join(".local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
    let mut setup = Command::new(&exe);
    super::setup_command::configure(&mut setup, root, "none").arg("setup");
    let result = setup.output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let path = root.join(".orch/setup/install.json");
    let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record["files"][exe.canonicalize().unwrap().to_str().unwrap()] = "previous build".into();
    fs::write(path, record.to_string()).unwrap();
    let result = setup.output().unwrap();
    assert!(result.status.success(), "{result:?}");
    assert!(uninstall(root, &["--yes"], "").contains("orch binary"));
    assert!(!exe.exists());
    assert!(
        !root
            .join(".orch/releases")
            .join(env!("CARGO_PKG_VERSION"))
            .exists()
    );
}

fn uninstall(root: &Path, args: &[&str], input: &str) -> String {
    let mut child = crate::setup_command::fixture(root)
        .env_clear()
        .env("HOME", root)
        .env("PATH", root.join("bin"))
        .arg("uninstall")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    crate::setup_command::cli_stdout(&stdout).to_owned()
}

#[test]
fn uninstall_preserves_existing_alias() {
    let tmp = home();
    let root = tmp.path();
    let alias = root.join(".claude/coordinator/notes.md");
    fs::create_dir_all(alias.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(root.join(".orch/notes/notes.md"), &alias).unwrap();
    install(root);
    uninstall(root, &["--yes"], "");
    assert!(alias.is_symlink());
}

#[test]
fn codex_worker_rules_are_repeatable_and_uninstalled() {
    let tmp = home();
    let root = tmp.path();
    let rules = root.join(".codex/rules/orch.rules");
    let personal = "# user rule\n";
    fs::create_dir_all(rules.parent().unwrap()).unwrap();
    fs::write(&rules, personal).unwrap();
    install(root);
    let installed = fs::read_to_string(&rules).unwrap();
    assert_eq!(
        installed.contains(r#"["orch","remote","take"]"#),
        cfg!(feature = "remote")
    );
    for path in [".claude/CLAUDE.md", ".codex/AGENTS.md"] {
        let text = fs::read_to_string(root.join(path)).unwrap();
        assert_eq!(
            text.matches("orch inbox <id>").count(),
            usize::from(cfg!(feature = "remote"))
        );
    }
    for command in ["orch-signal", "github-write", "heavy-slot"] {
        let path = root.join(".local/bin").join(command);
        assert!(
            installed.contains(&format!(r#"pattern=["{command}""#)),
            "{installed}"
        );
        assert!(
            installed.contains(&format!(r#"pattern=["{}""#, path.display())),
            "{installed}"
        );
    }
    assert!(!installed.contains(r#"pattern=["sh"]"#));
    install(root);
    assert_eq!(fs::read_to_string(&rules).unwrap(), installed);
    uninstall(root, &["--yes"], "");
    assert_eq!(fs::read_to_string(&rules).unwrap(), personal);
    fs::remove_file(&rules).unwrap();
    install(root);
    assert!(rules.is_file());
    uninstall(root, &["--yes"], "");
    assert!(!rules.exists());
}

#[test]
fn uninstall_keeps_data_edits_and_replaced_links() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    let link = root.join(".local/bin/heavy-slot");
    fs::remove_file(&link).unwrap();
    fs::write(&link, "mine").unwrap();
    let personal = root.join(".claude/CLAUDE.md");
    fs::OpenOptions::new()
        .append(true)
        .open(&personal)
        .unwrap()
        .write_all(b"extra\n")
        .unwrap();
    let settings = root.join(".claude/settings.json");
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    doc["mine"] = true.into();
    fs::write(&settings, doc.to_string()).unwrap();
    assert!(uninstall(root, &[], "n\n").contains("Uninstall orch?"));
    assert!(root.join(".local/bin/orch-signal").is_symlink());
    let summary = uninstall(root, &["--yes"], "");
    assert_partial(&summary);
    assert!(!root.join(".local/bin/orch-signal").is_symlink());
    assert!(root.join(".orch/settings.toml").is_file());
    assert_eq!(fs::read_to_string(link).unwrap(), "mine");
    assert_eq!(fs::read_to_string(personal).unwrap(), "personal\nextra\n");
    let text = fs::read_to_string(settings).unwrap();
    assert!(text.contains("mine") && text.contains("extra") && !text.contains("orch guard"));
    assert_eq!(uninstall(root, &["--yes"], ""), "Nothing to uninstall.\n");
}

#[test]
fn data_deletion_requires_explicit_consent() {
    for (args, reply, keep) in [
        (&[][..], "yes\n\n", true),
        (&[][..], "yes\nyes\n", false),
        (&["--yes", "--delete-data"][..], "", false),
    ] {
        let tmp = home();
        let root = tmp.path();
        install(root);
        let output = uninstall(root, args, reply);
        assert!(!output.contains("Restore the old kit"));
        assert_eq!(
            output.contains("Also delete your data (~/.orch)?"),
            args.is_empty()
        );
        assert_eq!(root.join(".orch").exists(), keep);
        assert!(root.join(".claude/settings.json").is_file());
        assert_eq!(uninstall(root, &["--yes"], ""), "Nothing to uninstall.\n");
    }
}

#[test]
fn reinstall_reuses_retained_reports() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    let reports = root.join(".claude/worker-reports");
    fs::write(reports.join("task"), "mine").unwrap();
    uninstall(root, &["--yes"], "");
    install(root);
    assert!(reports.is_symlink());
    assert_eq!(fs::read_to_string(reports.join("task")).unwrap(), "mine");
}

fn assert_partial(summary: &str) {
    assert!(summary.contains("hooks") && summary.contains("Skills"));
    assert!(summary.contains("Kept") && summary.contains("heavy-slot"));
    assert!(!summary.contains("Uninstalled orch."));
}
#[test]
fn rerun_recovers_usage_cache() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    let old = root.join(".claude/coordinator/usage-cache.json");
    let new = root.join(".orch/state/usage/usage-cache.json");
    for body in ["first", "stale"] {
        fs::remove_file(&old).unwrap();
        fs::write(&old, body).unwrap();
        let plan = super::command(root, "none").arg("plan").output().unwrap();
        assert!(plan.status.success(), "{plan:?}");
        install(root);
        assert_eq!(fs::read_link(&old).unwrap(), new);
        assert_eq!(fs::read_to_string(&new).unwrap(), "first");
    }
}

#[path = "move_setup.rs"]
mod move_setup;
#[path = "runtime_files.rs"]
mod runtime_files;
#[path = "upgrade.rs"]
mod upgrade;
