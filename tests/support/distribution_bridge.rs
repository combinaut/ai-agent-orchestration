use super::{Home, fs};

#[test]
fn legacy_downloads_direct_callers_to_setup_without_touching_a_clone() {
    let home = Home::new();
    fs::write(
        home.0.path().join("install.sh"),
        include_str!("../../install.sh"),
    )
    .unwrap();
    for args in [
        r#"-c "$(cat install.sh)" _"#,
        "install.sh --print-repo-path",
        "install.sh --links-only",
        "install.sh --env herdr",
        "install.sh --stage=link",
    ] {
        let out = home.run(&format!("bash {args}"), "ok", false);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("orch setup"));
        assert_eq!(out.stdout, b"");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn piped_release_opens_an_interactive_wizard() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let root = home.0.path();
    fs::copy(env!("CARGO_BIN_EXE_orch"), root.join("release")).unwrap();
    for tool in ["launchctl", "gh", "herdr", "claude", "codex"] {
        let path = root.join(tool);
        fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::remove_file(root.join("git")).unwrap();
    let out = home.run(&WIZARD.replace("INSTALL_LINE", super::INSTALL), "ok", false);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[cfg(target_os = "macos")]
const WIZARD: &str = r#"
export ORCH_WATCHERS_SERVICE=0 ORCH_ENV=none ORCH_HOME="$HOME/.orch" CODEX_HOME="$HOME/.codex"
export CLAUDE_CONFIG_DIR="$HOME/.claude" XDG_CONFIG_HOME="$HOME/.config" HERDR_SOCKET_PATH="$HOME/socket"
export TERM=xterm-256color
expect <<'EXPECT'
set timeout 20
set stty_init "rows 28 columns 110"
spawn /bin/bash -c {INSTALL_LINE}
expect {
    -exact "Which" { send "\033" }
    timeout { exit 1 }
    eof { exit 1 }
}
expect {
    -exact "Stop" { send "\r" }
    timeout { exit 1 }
    eof { exit 1 }
}
expect {
    eof { exit 0 }
    timeout { exit 1 }
}
EXPECT"#;
