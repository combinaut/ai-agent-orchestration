use super::{CODEX_HOOK, HOOK, Path, fixture, fs, output, setup_sandbox};
use std::os::unix::fs::PermissionsExt;

fn run(root: &Path, args: &[&str]) -> String {
    let mut cmd = setup_sandbox::isolated(root, &root.join("home/.local/bin/orch"));
    cmd.args(args);
    output(cmd)
}

fn install(root: &Path) {
    let exe = root.join("home/.local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_orch"), exe).unwrap();
    let curl = root.join("bin/curl");
    fs::write(
        &curl,
        format!(
            "#!/bin/sh\necho '{{\"tag_name\":\"v{}\"}}'\n",
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    fs::set_permissions(curl, fs::Permissions::from_mode(0o755)).unwrap();
    run(root, &["setup", "--env", "herdr"]);
}

#[test]
fn update_restores_missing_kit_files_once() {
    let temp = fixture();
    let root = temp.path();
    install(root);
    for name in [
        HOOK,
        CODEX_HOOK,
        "home/.codex/config.toml",
        "home/.orch/setup/links",
        "home/.orch/releases",
    ] {
        let file = root.join(name);
        fs::rename(&file, root.join(name.replace('/', "-"))).unwrap();
        assert!(
            run(root, &["update", "check"]).contains("need a refresh"),
            "{name}"
        );
        run(root, &["update", "apply"]);
        assert!(file.exists(), "{name}");
        assert!(
            run(root, &["update", "check"]).contains("up to date"),
            "{name}"
        );
    }
}

#[test]
fn update_explains_manual_rule_repairs() {
    let temp = fixture();
    let root = temp.path();
    install(root);
    let file = root.join("home/.codex/AGENTS.md");
    let broken = fs::read_to_string(&file)
        .unwrap()
        .replace("<!-- orchestration-rules:end -->", "");
    fs::write(&file, &broken).unwrap();
    for action in ["check", "apply", "check"] {
        let text = run(root, &["update", action]);
        assert!(
            text.contains("AGENTS.md") && text.contains("markers") && !text.contains("refresh"),
            "{text}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), broken);
    }
}

#[test]
fn update_explains_an_unwritable_herdr_hook() {
    let temp = fixture();
    let root = temp.path();
    install(root);
    let file = root.join(CODEX_HOOK);
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink("missing", &file).unwrap();
    for action in ["check", "apply", "check"] {
        let text = run(root, &["update", action]);
        assert!(
            text.contains("herdr-agent-state.sh")
                && text.contains("symbolic link")
                && !text.contains("refresh"),
            "{text}"
        );
    }
}

fn chrome_fixture(root: &Path) {
    let profile = if cfg!(target_os = "macos") {
        "home/Library/Application Support/Google/Chrome"
    } else {
        "home/.config/google-chrome"
    };
    fs::create_dir_all(root.join(profile)).unwrap();
    let claude = root.join("bin/claude");
    fs::write(&claude, "#!/bin/sh\necho 2.1.100\n").unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
    install(root);
    let alternate = root.join("other");
    fs::create_dir(&alternate).unwrap();
    let gh = alternate.join("gh");
    fs::write(&gh, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o755)).unwrap();
    for (name, version) in [("claude", "2.1.295"), ("herdr", "0.8.0")] {
        let file = alternate.join(name);
        fs::write(
            &file,
            format!("#!/bin/sh\n[ \"$1\" != auth ] || exit 1\necho {version}\n"),
        )
        .unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn chrome_uses_installed_gh_directory() {
    let temp = fixture();
    let root = temp.path();
    chrome_fixture(root);
    let gh = root.join("bin/gh");
    let launcher = root.join("home/.orch/state/pr-tabs/pr-tabs-host");
    let original = fs::read(&launcher).unwrap();
    let alternate_path = |args: &[&str]| {
        let mut cmd = setup_sandbox::isolated(root, &root.join("home/.local/bin/orch"));
        cmd.env(
            "PATH",
            format!(
                "{}/other:{}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin",
                root.display(),
                root.display()
            ),
        )
        .args(args);
        output(cmd)
    };
    let text = alternate_path(&["update", "check"]);
    assert!(text.contains("up to date"), "{text}");
    let notices = alternate_path(&["setup", "--env", "herdr"]);
    assert!(notices.contains("gh logged out"), "{notices}");
    assert!(!notices.contains("claude auth login"), "{notices}");
    assert_eq!(fs::read(&launcher).unwrap(), original);
    fs::set_permissions(gh, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(alternate_path(&["update", "check"]).contains("need a refresh"));
    alternate_path(&["update", "apply"]);
    assert!(alternate_path(&["update", "check"]).contains("up to date"));
}

#[test]
fn update_reports_unsupported_herdr_as_manual() {
    let temp = fixture();
    let root = temp.path();
    install(root);
    for version in ["herdr 0.8.0", "unknown"] {
        fs::write(
            root.join("bin/herdr"),
            format!("#!/bin/sh\necho '{version}'\n"),
        )
        .unwrap();
        assert_manual_update(root);
        let result = setup_sandbox::isolated(root, &root.join("home/.local/bin/orch"))
            .args(["doctor", "--json"])
            .output()
            .unwrap();
        let data: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(data["checks"]["Install"]["ok"], false);
        assert_eq!(data["checks"]["Herdr version"]["ok"], false);
    }
}

fn assert_manual_update(root: &Path) {
    for action in ["check", "apply"] {
        let text = run(root, &["update", action]);
        assert!(
            text.contains("Setup needs 0.9") && !text.contains("refresh"),
            "{text}"
        );
    }
}

#[test]
fn setup_preserves_crlf_in_settings() {
    let temp = fixture();
    let root = temp.path();
    let path = root.join("home/.orch/settings.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "# mine\r\n[legacy]\r\nexempt_paths = ['a']\r\n").unwrap();
    install(root);
    let text = fs::read_to_string(path).unwrap();
    assert!(
        text.starts_with("# mine\r\n") && !text.replace("\r\n", "").contains('\n'),
        "{text:?}"
    );
}
