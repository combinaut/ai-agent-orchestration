use super::*;

#[cfg(target_os = "macos")]
#[test]
fn legacy_state_waits_for_unload() {
    let tmp = home();
    let root = tmp.path();
    let coord = root.join(".claude/coordinator");
    let old = coord.join("v2/prod-context");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("host.json"), "old").unwrap();
    fs::write(old.join("context.json"), "old").unwrap();
    fs::write(
        old.join("coordinator-deliver.cursor"),
        r#"{"context":{"seq":50}}"#,
    )
    .unwrap();
    fs::write(root.join(".claude/orchestration.env"),"ORCH_V2_PR_SCOPE=org:example\nORCH_V2_WORKER_MODEL=worker\nORCH_V2_PRIMARY_REPO=owner/repo\nORCH_HERDR_BIN=/bin/echo\nORCH_HERDR_SOCKET=\"$HOME/socket&name\"\n").unwrap();
    fs::write(root.join("bin/launchctl"), MANAGER).unwrap();
    let label = "com.combinaut.coord-context-v2";
    let live = root.join("bin").join(label);
    fs::write(&live, "").unwrap();
    let mut cmd = command(root, false, "none");
    let first = runtime::run(&mut cmd, true);
    assert!(
        first.contains("renamed ORCH_V2_PR_SCOPE") && first.contains("set ORCH_WATCHERS_SERVICE=1")
    );
    let config = fs::read_to_string(root.join(".orch/settings.toml")).unwrap();
    assert!(config.contains("org:example") && config.contains("owner/repo"));
    let pending = runtime::run(cmd.env("ORCH_WATCHERS_SERVICE", "1"), true);
    assert!(pending.contains("launchctl bootout gui/") && pending.contains(label));
    assert!(!pending.contains("inbox-v2-context"));
    let log = fs::read_to_string(root.join("bin/services")).unwrap();
    assert!(
        !log.contains("bootstrap") && !log.contains("bootout"),
        "{log}"
    );
    finish_migration(root, &live, &mut cmd);
}

#[test]
fn custom_default_and_relative_configs() {
    let tmp = home();
    let root = tmp.path().canonicalize().unwrap();
    managers(&root);
    let mut cmd = command(&root, false, "none");
    cmd.current_dir(&root)
        .env("ORCH_HERDR_BIN", "")
        .env("ORCH_HERDR_SOCKET", "")
        .env("ORCH_PR_AUTHOR", "")
        .env("ORCH_PROVIDERS", "")
        .env("ORCH_PI_SMART_MODEL", "");
    let default = root.join(".orch/settings.toml");
    let text = format!("{CONFIG}providers.enabled=['claude','pi']\nmodels.pi_smart='lm/pi-file'\n");
    fs::write(root.join(".claude/orchestration.toml"), &text).unwrap();
    for path in [
        default.clone(),
        root.join("custom & <audit>.toml"),
        root.join("relative config.toml"),
    ] {
        if path != default {
            fs::write(&path, &text).unwrap();
            cmd.env("ORCH_CONFIG", config_argument(&path));
        }
        let out = runtime::run(&mut cmd, true);
        assert!(
            !out.lines().any(|l| l.starts_with("fill in")
                && (l.contains("ORCH_HERDR_BIN")
                    || l.contains("ORCH_PR_AUTHOR")
                    || l.contains("CODEX"))),
            "{out}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        check_config(&root, &path);
    }
}
fn config_argument(path: &Path) -> &Path {
    if path.ends_with("relative config.toml") {
        Path::new("relative config.toml")
    } else {
        path
    }
}

fn check_config(root: &Path, path: &Path) {
    let mac = cfg!(target_os = "macos");
    let platform = if mac { "macos" } else { "linux" };
    let dir = root
        .join(".claude/coordinator/watchers/service")
        .join(platform);
    let expected = path.display().to_string();
    let expected = if mac {
        expected.replace('&', "&amp;").replace('<', "&lt;")
    } else {
        expected
    };
    let mut count = 0;
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.is_symlink() {
            continue;
        }
        let body = fs::read_to_string(&path).unwrap();
        assert!(
            body.contains("ORCH_CONFIG") && body.contains(&expected),
            "{path:?} {body}"
        );
        if path.to_string_lossy().contains("-context.") {
            assert!(body.contains(if mac {
                "/socket&amp;name"
            } else {
                "/socket&name"
            }));
        }
        count += 1;
    }
    assert_eq!(count, 11);
}

#[cfg(target_os = "macos")]
fn finish_migration(root: &Path, live: &Path, cmd: &mut Command) {
    let state = root.join(".orch/state/watchers");
    assert!(!state.join("host.json").exists());
    fs::write(state.join("context.json"), "new").unwrap();
    fs::remove_file(live).unwrap();
    let out = runtime::run(cmd, true);
    assert!(
        out.split_once("copied state")
            .unwrap()
            .1
            .contains("registered ")
    );
    assert_eq!(
        fs::read_to_string(state.join("context.json")).unwrap(),
        "new"
    );
    assert_eq!(fs::read_to_string(state.join("host.json")).unwrap(), "old");
    assert!(!state.join("coordinator-deliver.cursor").exists());
    assert!(!runtime::run(cmd, true).contains("copied state"));
}
