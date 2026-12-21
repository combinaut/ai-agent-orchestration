//! Isolated GitHub CLI contracts.
use serde_json::Value;
use std::{
    env, fs,
    os::unix::fs::symlink,
    path::Path,
    process::{Command, ExitCode},
};
fn main() -> ExitCode {
    if env::var_os("FAKE_GH").is_some() {
        return fake();
    }
    poll();
    corrupt();
    writes();
    alias();
    timeout();
    contention();
    ExitCode::SUCCESS
}
fn fake() -> ExitCode {
    assert_eq!(env::var("GH_DEBUG").unwrap(), "api");
    match env::var("FAKE_GH").unwrap().as_str() {
        "echo" => {
            println!("{}", env::args().skip(1).collect::<Vec<_>>().join("|"));
            return ExitCode::from(23);
        }
        "hang" => loop {
            std::thread::park();
        },
        _ => (),
    }
    println!("{}", env::args().skip(1).collect::<Vec<_>>().join("|"));
    eprint!("{}", include_str!("fixtures/github/limited.txt"));
    ExitCode::SUCCESS
}
fn sandbox(path: &Path) -> Command {
    symlink(env::current_exe().unwrap(), path.join("gh")).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("PATH", path)
        .env("HOME", path)
        .env("GITHUB_POLL_STATE_DIR", path)
        .env("FAKE_GH", "yes")
        .arg("github");
    cmd
}
fn poll() {
    let root = tempfile::tempdir().unwrap();
    let mut cmd = sandbox(root.path());
    let result = cmd.args(["poll", "api", "two words"]).output().unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    assert_eq!(result.stderr, b"gh: rate limit exceeded\n");
    assert_eq!(result.stdout, b"api|two words\n");
    let data: Value =
        serde_json::from_slice(&fs::read(root.path().join("github.json")).unwrap()).unwrap();
    assert_eq!(data["callers"]["github_poll.py"]["limited"], 1);
    assert_eq!(data["pending_start"], false);
    let skipped = cmd.output().unwrap();
    assert_eq!(skipped.stdout, b"");
    assert!(String::from_utf8_lossy(&skipped.stderr).contains("cooldown"));
}
fn corrupt() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("github.json"), "[").unwrap();
    let result = sandbox(root.path()).arg("poll").output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("cooldown 60s"));
}
fn writes() {
    for (args, code, needle) in [
        ("pr ready 7 --undo=false", 1, "FAIL independent review"),
        (
            "pr -Rorg/repo merge 7 --squash",
            1,
            "FAIL independent review",
        ),
        ("pr ready --undo", 23, "pr|ready|--undo"),
        (
            "pr merge --disable-auto=true",
            23,
            "pr|merge|--disable-auto=true",
        ),
        ("--tim 240", 2, "unrecognized arguments: --tim"),
        ("--timeout 601 api", 2, "at most 600s"),
        ("--timeout 0 api", 1, "must be positive"),
        (
            "--repo org/repo pr ready",
            2,
            "unrecognized arguments: --repo",
        ),
    ] {
        check_write(args, code, needle);
    }
}
fn check_write(args: &str, code: i32, needle: &str) {
    let root = tempfile::tempdir().unwrap();
    let result = sandbox(root.path())
        .env("FAKE_GH", "echo")
        .arg("write")
        .args(args.split_whitespace())
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(code), "{result:?}");
    assert!(
        String::from_utf8_lossy(&[result.stdout, result.stderr].concat()).contains(needle),
        "{args}"
    );
    assert!(!root.path().join("github-write-holder.json").exists());
}
fn timeout() {
    let root = tempfile::tempdir().unwrap();
    let result = sandbox(root.path())
        .env("FAKE_GH", "hang")
        .args(["write", "--timeout", "2.5", "api"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("deadline"),
        "{result:?}"
    );
    let file = fs::File::open(root.path().join("github.lock")).unwrap();
    file.try_lock().unwrap();
}
fn contention() {
    let root = tempfile::tempdir().unwrap();
    let file = fs::File::create(root.path().join("github-write.lock")).unwrap();
    file.lock().unwrap();
    let result = sandbox(root.path())
        .args(["write", "--timeout", "0.1", "api"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("waiting for another retry"),
        "{result:?}"
    );
}
fn alias() {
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
