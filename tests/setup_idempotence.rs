//! Full setup with isolated tool adapters.
use std::{fs, io::Seek, path::Path, process::Command};
#[path = "support/setup_fixture.rs"]
mod setup_fixture;
#[path = "support/setup_sandbox.rs"]
mod setup_sandbox;
#[path = "support/setup_tree.rs"]
mod setup_tree;
#[path = "support/uninstall_herdr.rs"]
mod uninstall_herdr;

fn setup(root: &Path, args: &[&str]) -> String {
    let mut cmd = command(root, &["setup"]);
    cmd.args(args);
    output(cmd)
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
const CODEX_HOOK: &str = "home/.codex/herdr-agent-state.sh";
const CODEX_PLAN: &str = "install\tHerdr Codex integration";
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
fn herdr_hooks_are_previewed_without_installing() {
    let temp = fixture();
    let root = temp.path();
    let plan = output(command(
        root,
        &["setup", "plan", "--source", env!("CARGO_MANIFEST_DIR")],
    ));
    assert!(plan.lines().any(|line| line == PLAN), "{plan}");
    assert!(plan.lines().any(|line| line == CODEX_PLAN), "{plan}");
    assert!(!root.join(CODEX_HOOK).exists());
    assert!(!root.join(HOOK).exists());
    assert!(!root.join(SETTINGS).exists());

    let source = env!("CARGO_MANIFEST_DIR");
    let plan = setup(root, &["plan", "--source", source, "--env", "none"]);
    assert!(!plan.contains(PLAN) && !plan.contains(CODEX_PLAN));
    setup(root, &["--env", "none"]);
    assert!(!root.join(HOOK).exists() && !root.join(CODEX_HOOK).exists());
}

#[test]
fn setup_installs_only_selected_herdr_integrations() {
    for (var, value) in [
        ("ORCH_ENV", "none"),
        ("ORCH_PROVIDERS", "codex"),
        ("ORCH_PROVIDERS", "claude"),
    ] {
        let temp = fixture();
        let root = temp.path();
        let mut cmd = command(
            root,
            &["setup", "plan", "--source", env!("CARGO_MANIFEST_DIR")],
        );
        cmd.env(var, value);
        let plan = output(cmd);
        assert_eq!(plan.contains(PLAN), value == "claude");
        assert_eq!(plan.contains(CODEX_PLAN), value == "codex");
        let mut cmd = command(root, &["setup"]);
        cmd.env(var, value);
        let result = output(cmd);
        assert_eq!(
            result.contains("Herdr Claude integration"),
            value == "claude"
        );
        assert_eq!(result.contains("Herdr Codex integration"), value == "codex");
        assert_eq!(root.join(HOOK).exists(), value == "claude");
        assert_eq!(root.join(CODEX_HOOK).exists(), value == "codex");
    }
}

#[test]
fn herdr_hook_failure_is_reported_and_rolled_back() {
    let temp = fixture();
    let root = temp.path();
    let mut cmd = command(root, &["setup"]);
    cmd.env("FAIL_HOOK", "claude");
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
fn uninstall_recognizes_both_status_forms_and_keeps_custom_commands() {
    for command_name in [None, Some("orch statusline"), Some("personal")] {
        let temp = fixture();
        let root = temp.path();
        setup(root, &[]);
        let path = root.join(SETTINGS);
        let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        if let Some(name) = command_name {
            doc["statusLine"] = serde_json::json!({"type":"command","command":name});
        } else {
            doc["statusLine"]["refreshInterval"] = 30.into();
        }
        fs::write(&path, doc.to_string()).unwrap();
        output(command(root, &["uninstall", "--yes"]));
        let remaining = fs::read_to_string(path).unwrap_or_default();
        assert_eq!(
            remaining.contains("statusLine"),
            command_name == Some("personal")
        );
    }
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
            settings.contains("orch update hook")
                && settings.contains("orch claude-event")
                && settings.contains("herdr-agent-state.sh"),
            "{settings}"
        );
        assert!(!output(command(root, &["setup", "plan"])).contains(PLAN));
        let summary = output(command(root, &["uninstall", "--yes"]));
        assert_eq!(summary.contains("Herdr Claude integration"), !preexisting);
        assert_eq!(root.join(HOOK).exists(), preexisting);
        if preexisting {
            let settings = fs::read_to_string(root.join(SETTINGS)).unwrap();
            assert!(
                settings.contains("herdr-agent-state.sh")
                    && !settings.contains("orch claude-event")
                    && !settings.contains("orch update hook"),
                "{settings}"
            );
        }
    }
}
#[path = "support/codex_hook.rs"]
mod codex_hook;
#[path = "support/kit_refresh.rs"]
mod kit_refresh;
