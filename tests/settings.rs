//! Contracts captured from orch-settings.
use std::process::{Command, Output};

fn command(old: bool) -> Command {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    if old {
        command.arg0("orch-settings");
    } else {
        command.arg("settings");
    }
    command
        .env_clear()
        .env("HOME", "/tmp/orch-settings-fixture")
        .env("PATH", std::env::var_os("PATH").unwrap());
    command
}

fn run(old: bool, args: &[&str]) -> Output {
    command(old).args(args).output().unwrap()
}

const CUSTOM: &str = "tests/fixtures/settings/custom.toml";
const ERROR: &str = "tests/fixtures/settings/error.toml";

#[test]
fn saved_examples() {
    let good = run(false, &[CUSTOM]);
    assert_eq!(good.status.code(), Some(0));
    assert_eq!(good.stdout, include_bytes!("fixtures/settings/custom.out"));
    assert_eq!(good.stderr, include_bytes!("fixtures/settings/custom.err"));
    let bad = run(false, &[ERROR]);
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(bad.stdout, include_bytes!("fixtures/settings/error.out"));
    assert_eq!(bad.stderr, include_bytes!("fixtures/settings/error.err"));
}

#[test]
fn same_files_as_settings_alias() {
    for args in [
        &[CUSTOM][..],
        &[ERROR],
        &["--"],
        &["--", CUSTOM],
        &[ERROR, CUSTOM],
    ] {
        assert_eq!(run(false, args), run(true, args), "{args:?}");
    }
    let fresh = tempfile::tempdir().unwrap();
    let default = |old| command(old).env("HOME", fresh.path()).output().unwrap();
    let new = default(false);
    assert!(new.status.success(), "{new:?}");
    assert_eq!(new, default(true));
}

fn seed(home: &std::path::Path) {
    let dir = home.join(".claude");
    std::fs::create_dir_all(dir.join("coordinator")).unwrap();
    std::fs::create_dir_all(home.join(".orch/state/quota")).unwrap();
    for (old, new, text) in [
        ("orchestration.toml", "settings.toml", "pr.author='home'"),
        (
            "coordinator/quota-popup.json",
            "state/quota/quota-popup.json",
            r#"{"worker_avoidances":{"codex":4102444800.125}}"#,
        ),
    ] {
        let dest = home.join(".orch").join(new);
        std::fs::write(&dest, text).unwrap();
        std::os::unix::fs::symlink(dest, dir.join(old)).unwrap();
    }
}
#[test]
fn selected_files_and_quota_state() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed(home);
    for (config, args) in [
        ("", &[][..]),
        ("missing", &[]),
        (CUSTOM, &[]),
        ("missing", &[CUSTOM]),
    ] {
        let invoke = |old| {
            command(old)
                .env("HOME", home)
                .env("ORCH_CONFIG", config)
                .env("ORCH_STATUSLINE_BLOCKS", "usage,unknown,usage")
                .env("ORCH_HEAVY_SLOTS_MAX", "7")
                .args(args)
                .output()
                .unwrap()
        };
        assert_eq!(invoke(false), invoke(true), "{config} {args:?}");
    }
}

#[test]
fn invalid_utf8_and_syntax_errors() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("input");
    for bytes in [
        &b"pr.author='\xff'"[..],
        b"[pr\n",
        b"[",
        b"\"unterminated",
        b"[pr]\nauthor=\"\"\"",
        b"pr = 1\n[pr]",
        b"[pr]\n[pr]",
        b"\0",
        "\u{feff}pr.author=\"a\"".as_bytes(),
        b"pr.author = x",
        b"oops",
        b"[pr]\nauthor='a'\nauthor='b'",
    ] {
        std::fs::write(&path, bytes).unwrap();
        let args = [path.to_str().unwrap()];
        assert_eq!(run(false, &args), run(true, &args));
    }
}

#[test]
fn empty_home_uses_root() {
    let invoke = |old| command(old).env("HOME", "").output().unwrap();
    assert_eq!(invoke(false), invoke(true));
}

fn check_help(old: bool) {
    let name = if old {
        "orch-settings"
    } else {
        "orch settings"
    };
    for flag in ["--help", "-h"] {
        let out = run(old, &[flag]);
        assert!(out.status.success(), "{old} {flag}: {out:?}");
        assert_eq!(out.stderr, b"");
        assert!(String::from_utf8_lossy(&out.stdout).starts_with(&format!("usage: {name} ")));
        let repo = run(old, &["repo", flag]);
        assert!(repo.status.success(), "{old} repo {flag}: {repo:?}");
        assert_eq!(repo.stderr, b"");
        assert!(String::from_utf8_lossy(&repo.stdout).starts_with(&format!("usage: {name} repo ")));
        if old {
            for (args, alias) in [(vec![flag], out), (vec!["repo", flag], repo)] {
                let expected = String::from_utf8(run(false, &args).stdout).unwrap();
                assert_eq!(
                    alias.stdout,
                    expected.replace("orch settings", name).as_bytes()
                );
            }
        }
    }
}

#[test]
fn help_and_repo_usage() {
    check_help(false);
    check_help(true);
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("repo"), "[").unwrap();
    let out = command(false)
        .current_dir(temp.path())
        .arg("repo")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("orch settings repo"), "{err}");
    assert!(!err.contains("invalid TOML"), "{err}");
}
#[path = "settings/layers.rs"]
mod layers;
