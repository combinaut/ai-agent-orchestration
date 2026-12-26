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
