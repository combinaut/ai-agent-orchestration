use super::{Command, ExitCode, env, fs, sandbox, symlink};
use std::io::Write;

const PR: &str = "https://github.com/acme/app/pull/7";

pub(super) fn gh() -> ExitCode {
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::path::PathBuf::from(env::var_os("HOME").unwrap()).join("calls"))
        .unwrap();
    let args = env::args().skip(1).collect::<Vec<_>>().join(" ");
    writeln!(log, "{args}").unwrap();
    if args.starts_with("pr view") {
        eprintln!("evidence unavailable");
        return ExitCode::FAILURE;
    }
    println!("write attempted");
    ExitCode::SUCCESS
}

pub(super) fn writes() {
    for args in [
        "ready @",
        "merge --squash @",
        "ready @ --undo=false",
        "merge @ --disable-auto=false",
    ] {
        check(&format!("pr {args}"), "FAIL ", false);
    }
    check(
        "--repo acme/app pr ready @",
        "unrecognized arguments: --repo",
        false,
    );
    check("pr ready @ --repo", "flag needs an argument", false);
    check("pr comment @ --body evidence", "write attempted", true);
    for command in ["ready @ --undo", "merge @ --disable-auto"] {
        check(&format!("pr {command}"), "write attempted", true);
        check(&format!("pr {command}=true"), "write attempted", true);
    }
}

fn check(args: &str, message: &str, allowed: bool) {
    let root = tempfile::tempdir().unwrap();
    let args = args.replace('@', PR);
    let result = sandbox(root.path())
        .env("FAKE_GH", "contracts")
        .args(["write", "--timeout", "10"])
        .args(args.split_whitespace())
        .output()
        .unwrap();
    assert_eq!(result.status.success(), allowed, "{args} {result:?}");
    assert!(
        String::from_utf8_lossy(&[result.stdout, result.stderr].concat()).contains(message),
        "{args}"
    );
    let log = fs::read_to_string(root.path().join("calls")).unwrap_or_default();
    if allowed {
        assert_eq!(log, format!("{args}\n"));
    } else if message.starts_with("FAIL") {
        assert!(
            log.starts_with("pr view ") && log.lines().count() == 1,
            "{args} {log}"
        );
    } else {
        assert_eq!(log, "");
    }
}

pub(super) fn chained_alias() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    symlink(env!("CARGO_BIN_EXE_orch"), root.path().join("hop")).unwrap();
    symlink("../hop", bin.join("github-write")).unwrap();
    symlink(env::current_exe().unwrap(), bin.join("gh")).unwrap();
    let output = Command::new("github-write")
        .env_clear()
        .current_dir(root.path())
        .env("HOME", root.path())
        .env("PATH", &bin)
        .env("FAKE_GH", "echo")
        .arg("marker")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(23), "{output:?}");
    assert_eq!(output.stdout, b"marker\n");
}
pub(super) fn alias() {
    let root = tempfile::tempdir().unwrap();
    let alias = root.path().join("github-write");
    symlink(env!("CARGO_BIN_EXE_orch"), &alias).unwrap();
    symlink(env::current_exe().unwrap(), root.path().join("gh")).unwrap();
    let result = Command::new(alias)
        .env_clear()
        .env("PATH", root.path())
        .env("HOME", root.path())
        .env("FAKE_GH", "echo")
        .args(["--timeout", "10", "pr", "create", "--title", "two words"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(23), "{result:?}");
    assert_eq!(result.stdout, b"pr|create|--title|two words\n");
}

pub(super) fn lock_stays_with_poller() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let mut cmd = sandbox(root.path());
    let gh = root.path().join("gh");
    fs::remove_file(&gh).unwrap();
    fs::write(
        &gh,
        r#"#!/bin/sh
if [ -d /proc/$$/fd ]; then
    for fd in /proc/$$/fd/*; do
        if [ "$fd" -ef "$HOME/github.lock" ]; then echo inherited; fi
    done
else
    /usr/sbin/lsof -a -p $$ -Fn "$HOME/github.lock" 2>/dev/null || :
fi
"#,
    )
    .unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o700)).unwrap();
    let result = cmd.args(["poll", "api", "test"]).output().unwrap();
    assert!(
        result.status.success() && result.stdout.is_empty(),
        "{result:?}"
    );
}
