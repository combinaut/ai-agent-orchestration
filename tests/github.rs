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
    ExitCode::SUCCESS
}
fn fake() -> ExitCode {
    assert_eq!(env::var("GH_DEBUG").unwrap(), "api");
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
