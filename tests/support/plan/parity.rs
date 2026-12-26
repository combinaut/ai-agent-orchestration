use super::super::{integrations::DEFAULT_MANAGER, runtime::run, services::CONFIG};
use super::*;
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;

pub(super) fn merged(path: &Path, change: &str) {
    let settings: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let (key, value) = change.split_once(' ').unwrap();
    match key {
        "permissions.allow" => assert!(
            settings["permissions"]["allow"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == value)
        ),
        "statusLine" => assert_eq!(settings["statusLine"]["command"], value),
        _ => {
            let command = value
                .strip_prefix("Bash ")
                .or_else(|| value.strip_prefix("AskUserQuestion "))
                .unwrap_or(value)
                .trim_start();
            let groups = settings["hooks"][key].as_array().unwrap();
            assert!(
                groups
                    .iter()
                    .flat_map(|g| g["hooks"].as_array().unwrap())
                    .any(|h| h["command"] == command),
                "{change}"
            );
        }
    }
}

#[test]
fn migration_and_service_preview() {
    let tmp = home();
    let root = tmp.path();
    fs::write(
        root.join(".claude/orchestration.env"),
        "ORCH_PR_AUTHOR=me\nORCH_HEAVY_SLOTS_MAX=6\nORCH_BIG_REPO_REMOTES=acme/webapp\n",
    )
    .unwrap();
    let settings = root.join(".claude/settings.json");
    fs::write(&settings,r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"mine"}]}]},"statusLine":{"command":"custom"},"permissions":{"allow":["personal"]},"theme":"dark"}"#).unwrap();
    let plan = preview(root, "none", &[], 0);
    for needle in [
        "move\t",
        "orchestration.env.bak",
        "repo-snippets/acme/webapp.toml",
        "backup\t",
        "settings.json\tSessionStart ",
    ] {
        assert!(plan.contains(needle), "{needle}");
    }
    assert!(!plan.contains("statusLine"));
    run(&mut command(root, "none"), true);
    check_migration(root, &settings);
    assert_eq!(preview(root, "none", &[], 0), "");
    service_preview(root);
}

const HERDR: &str = r#"#!/bin/sh
case "$*" in
 --version) echo herdr 0.9.5;;
 integration\ *) export CODEX_HOME="${CODEX_HOME:-$HOME/.codex}" CLAUDE_CONFIG_DIR="${CLAUDE_CONFIG_DIR:-$HOME/.claude}"
   exec "$HOME/bin/herdr-claude" "$@";;
 'workspace list') echo server_not_running >&2; exit 1;;
 'plugin list') cat "$HOME/bin/links" 2>/dev/null || :;;
 'plugin link '*)
  name=${3##*/}
  echo "- combinaut.${name%-plugin} [local:$3]" >> "$HOME/bin/links";;
esac
exit 0
"#;
fn configured(root: &Path) {
    fs::write(root.join("bin/herdr"), HERDR).unwrap();
    let hook = root.join("bin/herdr-claude");
    fs::write(&hook, include_str!("../../fixtures/herdr-claude.sh")).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    for manager in ["launchctl", "systemctl"] {
        fs::write(root.join("bin").join(manager), DEFAULT_MANAGER).unwrap();
    }
    fs::write(root.join(".orch/settings.toml"), CONFIG).unwrap();
}

fn service_preview(root: &Path) {
    configured(root);
    let plan = preview(root, "herdr", &[], 0);
    for needle in [
        "register\t",
        "agents-plugin",
        "HerdrSidebarIcons-Regular.ttf",
    ] {
        assert!(plan.contains(needle));
    }
    run(&mut command(root, "herdr"), true);
    let links = fs::read_to_string(root.join("bin/links")).unwrap();
    for line in plan.lines() {
        let (op, path) = line.split_once('\t').unwrap();
        match op {
            "write" | "register" => assert!(Path::new(path).is_file(), "{line}"),
            "link-plugin" => assert!(links.contains(path), "{line}"),
            _ => (),
        }
    }
    assert_eq!(preview(root, "herdr", &[], 0), "");
}

#[test]
fn invalid_open_work_does_not_change_plan_or_apply() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    configured(root);
    let file = root.join(".orch/state/open-work/open-work.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let expected = preview(root, "herdr", &[], 0);
    for data in ["{", "{}"] {
        fs::write(&file, data).unwrap();
        assert_eq!(preview(root, "herdr", &[], 0), expected);
    }
    for data in ["{", "{}"] {
        fs::write(&file, data).unwrap();
        let text = run(&mut command(root, "herdr"), true);
        assert!(text.contains("daily legacy map job (set legacy.map_repo"));
        assert!(!text.contains("open-work.json"));
        assert_eq!(fs::read_to_string(&file).unwrap(), data);
    }
    assert!(
        root.join(".claude/coordinator/service/linux/orch.coord-legacy-map.service.template")
            .is_symlink()
    );
    let dir = root.join(".claude/coordinator/service");
    let unit = dir.join(if cfg!(target_os = "macos") {
        "macos/orch.coord-legacy-map.plist"
    } else {
        "linux/orch.coord-legacy-map.service"
    });
    assert!(!unit.exists());
    verify_daily_map(root, &file, &unit);
}

fn verify_daily_map(root: &Path, file: &Path, unit: &Path) {
    let repo = root.join("product repo");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join(".orchestration.toml"), "legacy.scan=true").unwrap();
    fs::write(
        file,
        serde_json::json!({"repos":[],"clones":[repo]}).to_string(),
    )
    .unwrap();
    assert!(preview(root, "herdr", &[], 0).contains("orch.coord-legacy-map"));
    run(&mut command(root, "herdr"), true);
    let body = fs::read_to_string(unit).unwrap();
    assert!(body.contains(repo.to_str().unwrap()) && body.contains(env!("CARGO_BIN_EXE_orch")));
    assert!(body.contains("ORCH_CONFIG") && body.contains(".orch/settings.toml"));
    if cfg!(target_os = "macos") {
        assert!(body.contains("StartCalendarInterval"));
    }
}

fn check_migration(root: &Path, settings: &Path) {
    assert!(root.join(".claude/orchestration.env.bak").exists());
    assert!(
        fs::read_to_string(root.join(".orch/repo-snippets/acme/webapp.toml"))
            .unwrap()
            .contains("big_repo = true")
    );
    let cfg: toml::Table = fs::read_to_string(root.join(".orch/settings.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(cfg["pr"]["author"].as_str(), Some("me"));
    assert_eq!(cfg["heavy_slots"]["max"].as_integer(), Some(6));
    let data: Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert_eq!(data["theme"], "dark");
    assert_eq!(data["statusLine"]["command"], "custom");
    assert_eq!(data["permissions"]["allow"][0], "personal");
    assert_eq!(
        data["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "mine"
    );
}
