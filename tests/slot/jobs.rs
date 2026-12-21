use std::io::Write;
use std::process::Command;

use super::sandbox::{Sandbox, Tool};
use super::support::collect;
use super::taker::wait;

#[test]
fn job_gets_stdin_and_its_status_passes_through() {
    let sandbox = Sandbox::new();
    for (script, status) in [
        ("cat", 0),
        ("cat; exit 42", 42),
        ("cat; kill -KILL $$", 137),
    ] {
        let mut take = sandbox.take(Tool::New, "a-job", script).spawn().unwrap();
        take.stdin.take().unwrap().write_all(b"input").unwrap();
        let output = collect(take);
        assert_eq!(output.stdout, b"input");
        assert_eq!(output.status.code(), Some(status));
        assert!(!sandbox.slot_file("a-job").exists());
    }
}

#[test]
fn gate_exits_on_parent_death_without_running_the_command() {
    use std::os::{fd::OwnedFd, unix::net::UnixStream};
    let (parent, gate) = UnixStream::pair().unwrap();
    let mut holder = Command::new("cat")
        .stdin(OwnedFd::from(parent))
        .spawn()
        .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .args(["__slot-exec", "sh", "-c", "exit 42"])
        .stdin(OwnedFd::from(gate))
        .spawn()
        .unwrap();
    holder.kill().unwrap();
    wait(&mut holder);
    assert_eq!(wait(&mut child).code(), Some(126));
}

#[test]
fn job_sees_its_pid_published_and_inherits_stderr() {
    let s = Sandbox::new();
    let child = s
        .take(
            Tool::New,
            "a-job",
            r#"read pid < "$ORCH_HEAVY_SLOTS_DIR/a-job" && test "$pid" = "$$" && echo ready >&2"#,
        )
        .spawn()
        .unwrap();
    let result = collect(child);
    assert!(result.status.success());
    assert_eq!(result.stderr, b"ready\n");
}
