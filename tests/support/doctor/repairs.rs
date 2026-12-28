use super::{Command, Path, fs, home, setup_command};
use std::io::{Seek, Write};

fn install(root: &Path) {
    let exe = root.join(".local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
    setup(root, &exe);
}

fn setup(root: &Path, exe: &Path) {
    let out = setup_command::configure(&mut Command::new(exe), root, "none")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .arg("setup")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn checks(root: &Path) -> serde_json::Value {
    provider_checks(root, "claude,codex")
}

fn provider_checks(root: &Path, providers: &str) -> serde_json::Value {
    let curl = root.join("bin/curl");
    fs::write(
        &curl,
        format!(
            "#!/bin/sh\necho '{{\"tag_name\":\"v{}\"}}'\n",
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    fs::set_permissions(curl, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    for name in ["codex", "brew"] {
        let stub = root.join("bin").join(name);
        if !stub.exists() {
            std::os::unix::fs::symlink("/usr/bin/false", stub).unwrap();
        }
    }
    let mut cmd = Command::new(root.join(".local/bin/orch-doctor"));
    let out = setup_command::configure(&mut cmd, root, "none")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("ORCH_PROVIDERS", providers)
        .arg("--json")
        .output()
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    data["checks"].clone()
}

#[test]
fn cellar_upgrade_preserves_command_links() {
    let temp = home();
    let root = &temp.path().canonicalize().unwrap();
    let stable = root.join("bin/orch");
    for version in ["1", "2"] {
        let exe = root.join(format!("Cellar/orch/{version}/bin/orch"));
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
        if version == "2" {
            fs::remove_file(&stable).unwrap();
        }
        std::os::unix::fs::symlink(&exe, &stable).unwrap();
        if version == "1" {
            setup(root, &stable);
        }
    }
    fs::remove_dir_all(root.join("Cellar/orch/1")).unwrap();
    let alias = root.join(".local/bin/orch-doctor");
    assert_eq!(fs::read_link(alias).unwrap(), stable);
    guards::check_launchers(root, &stable);
    for name in checks(root).as_object().unwrap().keys() {
        assert!(!name.starts_with(".local/bin/"), "{name}");
    }
}

#[test]
fn doctor_alias_checks_the_installed_executable() {
    let temp = home();
    let root = temp.path();
    install(root);
    let data = checks(root);
    for (name, check) in data.as_object().unwrap() {
        assert!(!name.starts_with(".local/bin/"), "{name} {check}");
    }
}

#[path = "repairs/guards.rs"]
mod guards;
#[path = "repairs/rules.rs"]
mod rules;

#[test]
fn doctor_reports_rules_that_setup_writes_or_skips() {
    let temp = home();
    let root = temp.path();
    install(root);
    let claude = root.join(".claude/CLAUDE.md");
    let codex = root.join(".codex/AGENTS.md");
    let commands = root.join(".codex/rules/orch.rules");
    let original = fs::read_to_string(&claude).unwrap();
    fs::write(&claude, original.replace("<!-- orchestration:end -->", "")).unwrap();
    let text = fs::read_to_string(&codex).unwrap();
    let target = root.join("personal.md");
    fs::rename(&codex, &target).unwrap();
    std::os::unix::fs::symlink(&target, &codex).unwrap();
    fs::write(&codex, text.replace("Copied from", "Edited from")).unwrap();
    let data = checks(root);
    for name in ["Claude rules", "Codex AGENTS.md"] {
        assert_eq!(data[name]["ok"], false, "{name}: {}", data[name]);
    }
    let out = super::command(root, "none").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains("CLAUDE.md") && stdout.contains("markers"),
        "{stdout}"
    );
    assert!(fs::read_to_string(&codex).unwrap().contains("Copied from"));
    fs::remove_file(&claude).unwrap();
    std::os::unix::fs::symlink("missing/CLAUDE.md", &claude).unwrap();
    let rules = fs::read_to_string(&commands).unwrap();
    fs::write(&commands, rules.trim_end().rsplit_once('\n').unwrap().0).unwrap();
    let data = checks(root);
    for name in ["Claude rules", "Codex command rules"] {
        assert_eq!(data[name]["ok"], false, "{name}: {}", data[name]);
    }
}

#[test]
fn doctor_repairs_missing_files_and_watchers() {
    let temp = home();
    let root = temp.path();

    prepare(root);
    let missing = [
        ".agents/skills/architect",
        ".codex/AGENTS.md",
        ".gemini/config/plugins/ai-agent-orchestration/hooks.json",
    ];
    for path in missing {
        fs::remove_file(root.join(path)).unwrap();
    }
    fs::remove_file(root.join("services")).unwrap();
    fs::remove_file(root.join(".local/bin/orch-signal")).unwrap();
    batch(
        root,
        br#"[["setup","gemini"],["setup","codex"],["setup","watchers"]]"#,
    );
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

fn batch(root: &Path, commands: &[u8]) {
    let mut plan = tempfile::tempfile().unwrap();
    plan.write_all(commands).unwrap();
    plan.rewind().unwrap();
    let template = super::command(root, "none");
    let out = crate::setup_command::fixture(root)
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
    let result = super::command(root, "none").output().unwrap();
    assert!(result.status.success(), "{result:?}");
}

#[path = "repairs/kit.rs"]
mod kit;
