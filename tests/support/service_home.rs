use super::{Command, Path, fs, home, setup_command};
use std::{io::Write, process::Output};

const NOTICE: &str =
    "Background watchers were not registered because the home folder is not the account's own.";

fn log(root: &Path) -> std::path::PathBuf {
    root.join("bin/service-calls")
}

fn record(root: &Path) {
    for manager in ["launchctl", "systemctl"] {
        fs::write(
            root.join("bin").join(manager),
            "#!/bin/sh\necho \"$*\" >> \"$HOME/bin/service-calls\"\ncase \"$*\" in\nprint*|*is-active*) exit 1;;\nesac\n",
        )
        .unwrap();
    }
    fs::write(
        root.join(".claude/orchestration.toml"),
        super::services::CONFIG,
    )
    .unwrap();
}

fn actual(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    setup_command::configure(&mut command, root, "none").env("ORCH_WATCHERS_SERVICE", "1");
    command
}

fn skipped(output: Output, root: &Path) -> String {
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().filter(|line| *line == NOTICE).count(), 1);
    assert!(!log(root).exists(), "{:?}", fs::read_to_string(log(root)));
    stdout
}

#[test]
fn foreign_home_skips_setup_and_plan_even_with_services_enabled() {
    let temp = home();
    let root = temp.path();
    record(root);
    let plan = skipped(actual(root).args(["setup", "plan"]).output().unwrap(), root);
    assert!(!plan.contains("register\t"));
    let install = skipped(actual(root).arg("setup").output().unwrap(), root);
    assert!(install.contains("Done:"));
}

#[test]
fn canonical_account_home_registers_through_a_symlink() {
    let temp = home();
    let root = temp.path();
    record(root);
    let alias = root.join("home-alias");
    std::os::unix::fs::symlink(root, &alias).unwrap();
    let output = super::command(root, "none")
        .env("HOME", alias)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_registration(root);
}

fn installed(root: &Path) -> std::path::PathBuf {
    record(root);
    let output = super::command(root, "none").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_registration(root);
    fs::remove_file(log(root)).unwrap();
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".orch/setup/install.json")).unwrap()).unwrap();
    record["services"][0].as_str().unwrap().into()
}

fn assert_registration(root: &Path) {
    let calls = fs::read_to_string(log(root)).unwrap();
    let registration = if cfg!(target_os = "macos") {
        "bootstrap "
    } else {
        "enable --now "
    };
    assert!(calls.contains(registration), "{calls}");
}

#[test]
fn foreign_home_upgrades_without_service_calls() {
    let temp = home();
    let root = temp.path();
    installed(root);
    let repo = root.join(".orch/releases").join(env!("CARGO_PKG_VERSION"));
    super::update::advance(root, &repo);
    let output = actual(root)
        .env("ORCH_REPO_URL", root.join("fixture"))
        .arg("setup")
        .output()
        .unwrap();
    skipped(output, root);
    assert!(root.join(".agents/skills/test-update/SKILL.md").is_file());
}

#[test]
fn foreign_home_skips_stale_removal_and_relocation_restart() {
    let temp = home();
    let root = temp.path();
    let unit = installed(root);
    let stale = unit.with_file_name(format!(
        "orch.coord-watcher-stale.{}",
        unit.extension().unwrap().to_string_lossy()
    ));
    fs::write(&stale, "old unit").unwrap();
    let journal = root.join(".orch/setup/journal");
    fs::write(
        journal.join("services"),
        serde_json::json!([unit]).to_string(),
    )
    .unwrap();
    fs::write(journal.join("restart"), "").unwrap();
    skipped(actual(root).arg("setup").output().unwrap(), root);
    assert!(stale.exists());
    assert!(!journal.join("restart").exists());
}

#[test]
fn foreign_home_skips_doctor_watcher_repair() {
    let temp = home();
    let root = temp.path();
    let unit = installed(root);
    fs::remove_file(&unit).unwrap();
    let mut input = tempfile::NamedTempFile::new_in(root).unwrap();
    input.write_all(br#"[["setup","watchers"]]"#).unwrap();
    let output = actual(root)
        .arg("doctor-batch")
        .stdin(fs::File::open(input.path()).unwrap())
        .output()
        .unwrap();
    skipped(output, root);
    assert!(!unit.exists());
}

#[test]
fn foreign_home_skips_uninstall_service_removal() {
    let temp = home();
    let root = temp.path();
    installed(root);
    skipped(
        actual(root).args(["uninstall", "--yes"]).output().unwrap(),
        root,
    );
    assert!(!root.join(".orch/setup/install.json").exists());
}
