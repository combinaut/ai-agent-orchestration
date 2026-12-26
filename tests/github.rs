//! Isolated GitHub CLI contracts.
#[path = "github/contracts.rs"]
mod contracts;
#[path = "github/write.rs"]
mod write;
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
    if env::args().any(|a| a == "--list") {
        if !env::args().any(|a| a == "--ignored") {
            println!("main: test");
        }
        return ExitCode::SUCCESS;
    }
    contracts::chained_alias();
    contracts::writes();
    contracts::poll_help_and_empty();
    poll_refuses_writes();
    poll_accepts_reads();
    poll();
    contracts::lock_stays_with_poller();
    corrupt();
    writes();
    contracts::alias();
    contracts::write_separator();
    timeout();
    contention();
    cancel();
    write::run();
    ExitCode::SUCCESS
}
fn fake() -> ExitCode {
    assert_eq!(env::var("GH_DEBUG").unwrap(), "api");
    match env::var("FAKE_GH").unwrap().as_str() {
        "contracts" => return contracts::gh(),
        "echo" => {
            println!("{}", env::args().skip(1).collect::<Vec<_>>().join("|"));
            return ExitCode::from(23);
        }
        "cancel" => {
            let _socket =
                std::os::unix::net::UnixStream::connect(env::var("READY").unwrap()).unwrap();
            park()
        }
        "hang" => park(),
        "denied" => return write::deny(),
        "bad-holder" => return write::bad_holder(),
        "remove-holder" => return write::remove_holder(),
        "record-start" => return write::record_start(),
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
fn poll_refuses_writes() {
    for args in [
        &["pr", "merge", "5"][..],
        &["api", "-X", "DELETE", "repos/a/b"],
        &["api", "repos/a/b", "-f", "title=test"],
        &["alias", "set", "x", "list"],
        &[
            "api",
            "graphql",
            "-f",
            "query=query { viewer { login } } mutation { test }",
        ],
        &["api", "graphql", "-F", "query=@file"],
        &["api", "--input", "data", "repos/a/b"],
    ] {
        let root = tempfile::tempdir().unwrap();
        let out = sandbox(root.path())
            .arg("poll")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("orch github write"));
        assert!(!root.path().join("github.json").exists());
    }
}
fn poll_accepts_reads() {
    for args in [
        &["pr", "view", "5"][..],
        &["run", "list"],
        &["api", "repos/a/b"],
        &["api", "-XGET", "repos/a/b", "-f", "page=1"],
        &["api", "graphql", "-f", "query=query { viewer { login } }"],
    ] {
        let root = tempfile::tempdir().unwrap();
        let out = sandbox(root.path())
            .env("FAKE_GH", "echo")
            .arg("poll")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(23), "{args:?}: {out:?}");
    }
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
    let result = sandbox(root.path())
        .args(["poll", "api", "user"])
        .output()
        .unwrap();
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
fn park() -> ! {
    loop {
        std::thread::park();
    }
}
fn cancel() {
    use rustix::process::{Pid, Signal, kill_process};
    use std::os::unix::net::UnixListener;
    let root = tempfile::tempdir().unwrap();
    let ready = root.path().join("ready");
    let listener = UnixListener::bind(&ready).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = sandbox(root.path())
        .env("FAKE_GH", "cancel")
        .env("READY", &ready)
        .args(["write", "--timeout", "5", "api"])
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    let socket = loop {
        if let Ok((stream, _)) = listener.accept() {
            break stream;
        }
        assert!(start.elapsed().as_secs() < 5);
        std::thread::yield_now();
    };
    let lock = fs::File::open(root.path().join("github.lock")).unwrap();
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(143));
    socket.set_nonblocking(true).unwrap();
    assert_eq!(std::io::Read::read(&mut &socket, &mut [0]).unwrap(), 0);
    lock.try_lock().unwrap();
    assert!(!root.path().join("github-write-holder.json").exists());
}
