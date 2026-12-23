//! Full setup with isolated tool adapters.
use std::{
    fs,
    io::{Seek, Write},
    path::Path,
    process::Command,
};

#[path = "support/setup_fixture.rs"]
mod setup_fixture;
#[path = "support/setup_sandbox.rs"]
mod setup_sandbox;
#[path = "support/setup_tree.rs"]
mod setup_tree;

fn setup(root: &Path, args: &[&str]) -> String {
    let output = setup_sandbox::isolated(root, Path::new(env!("CARGO_BIN_EXE_orch")))
        .arg("setup")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn repeated_setup_leaves_the_install_untouched() {
    let temp = setup_fixture::Home::new();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    setup_sandbox::tools(&root);
    setup(&root, &["--env", "herdr"]);
    let before = setup_tree::Tree::capture(&home, true, &[]);
    for _ in 2..=3 {
        assert_eq!(
            setup(&root, &["plan"]),
            "Background watchers were not registered because the home folder is not the account's own.\n"
        );
        setup(&root, &["--env", "herdr"]);
        before.compare(&setup_tree::Tree::capture(&home, true, &[]));
    }
}

const HOOK: &str = "home/.claude/hooks/herdr-agent-state.sh";
const SETTINGS: &str = "home/.claude/settings.json";
const PLAN: &str = "install\tHerdr Claude integration";

fn fixture() -> setup_fixture::Home {
    let temp = setup_fixture::Home::new();
    let root = temp.path();
    fs::create_dir(root.join("home")).unwrap();
    setup_sandbox::tools(root);
    temp
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut cmd = setup_sandbox::isolated(root, Path::new(env!("CARGO_BIN_EXE_orch")));
    cmd.args(args);
    cmd
}

fn output(mut cmd: Command) -> String {
    let result = cmd.output().unwrap();
    assert!(result.status.success(), "{result:?}");
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn herdr_claude_is_previewed_without_installing() {
    let temp = fixture();
    let root = temp.path();
    let plan = output(command(
        root,
        &["setup", "plan", "--source", env!("CARGO_MANIFEST_DIR")],
    ));
    assert!(plan.lines().any(|line| line == PLAN), "{plan}");
    assert!(!root.join(HOOK).exists());
    assert!(!root.join(SETTINGS).exists());
}

#[test]
fn setup_skips_the_hook_without_herdr_or_claude() {
    for (var, value) in [("ORCH_ENV", "none"), ("ORCH_PROVIDERS", "codex")] {
        let temp = fixture();
        let root = temp.path();
        let mut cmd = command(
            root,
            &["setup", "plan", "--source", env!("CARGO_MANIFEST_DIR")],
        );
        cmd.env(var, value);
        assert!(!output(cmd).contains(PLAN));
        let mut cmd = command(root, &["setup"]);
        cmd.env(var, value);
        assert!(!output(cmd).contains("Herdr Claude integration"));
        assert!(!root.join(HOOK).exists());
    }
}

#[test]
fn herdr_hook_failure_is_reported_and_rolled_back() {
    let temp = fixture();
    let root = temp.path();
    let mut cmd = command(root, &["setup"]);
    cmd.env("FAIL_HOOK", "1");
    let text = output(cmd);
    assert!(
        text.contains("Herdr Claude integration failed") && text.contains("could not install hook"),
        "{text}"
    );
    assert!(!root.join(HOOK).exists());
    assert!(
        fs::read_to_string(root.join(SETTINGS))
            .unwrap()
            .contains("orch update hook")
    );
    assert!(root.join("home/.codex/AGENTS.md").is_file());
    assert!(output(command(root, &["setup"])).contains("installed       Herdr Claude integration"));
}

#[test]
fn uninstall_removes_only_the_integration_that_setup_installed() {
    for (preexisting, outdated) in [(false, false), (true, false), (true, true)] {
        let temp = fixture();
        let root = temp.path();
        if preexisting {
            fs::create_dir(root.join("home/.claude")).unwrap();
            let mut cmd = setup_sandbox::isolated(root, &root.join("bin/herdr"));
            cmd.args(["integration", "install", "claude"]);
            output(cmd);
        }
        if outdated {
            fs::write(root.join(HOOK), "old").unwrap();
        }
        setup(root, &[]);
        let settings = fs::read_to_string(root.join(SETTINGS)).unwrap();
        assert!(
            settings.contains("orch update hook") && settings.contains("herdr-agent-state.sh"),
            "{settings}"
        );
        assert!(!output(command(root, &["setup", "plan"])).contains(PLAN));
        let summary = output(command(root, &["uninstall", "--yes"]));
        assert_eq!(summary.contains("Herdr Claude integration"), !preexisting);
        assert_eq!(root.join(HOOK).exists(), preexisting);
        if preexisting {
            let settings = fs::read_to_string(root.join(SETTINGS)).unwrap();
            assert!(
                settings.contains("herdr-agent-state.sh") && !settings.contains("orch update hook"),
                "{settings}"
            );
        }
    }
}

fn check_hook(root: &Path) -> serde_json::Value {
    let out = command(root, &["doctor", "--json"]).output().unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        doc["checks"]["Herdr Claude integration"]["ok"].is_boolean(),
        "{doc}"
    );
    doc["checks"]["Herdr Claude integration"].clone()
}

#[test]
fn doctor_warns_about_missing_and_outdated_hooks_and_repairs_them() {
    let temp = fixture();
    let root = temp.path();
    setup(root, &[]);
    for issue in ["missing", "outdated", "missing registration"] {
        match issue {
            "missing" => fs::remove_file(root.join(HOOK)).unwrap(),
            "outdated" => fs::write(root.join(HOOK), "old").unwrap(),
            _ => fs::write(root.join(SETTINGS), "{}").unwrap(),
        }
        let check = check_hook(root);
        assert_eq!(check["ok"], false);
        let message = check["message"].as_str().unwrap();
        assert!(
            message.contains(issue.split_whitespace().next().unwrap())
                && message.contains("Architects cannot hand over"),
            "{message}"
        );
        let mut plan = tempfile::tempfile().unwrap();
        plan.write_all(br#"[["setup","herdr-claude"]]"#).unwrap();
        plan.rewind().unwrap();
        let mut cmd = command(root, &["doctor-batch"]);
        cmd.stdin(plan).stderr(tempfile::tempfile().unwrap());
        output(cmd);
        assert_eq!(check_hook(root)["ok"], true);
    }
}
