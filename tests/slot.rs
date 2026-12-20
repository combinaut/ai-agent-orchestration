//! Checks `orch slot` with real jobs, next to the old heavy-slot.

mod support;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};
use support::{collect, output, within};

use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process, test_kill_process_group};
use tempfile::TempDir;

/// Prints its process group, then holds its slot until its stdin is closed.
const HOLD: &str = "echo $$; cat";
/// Holds its slot with a second process in its group.
const PAIR: &str = "sleep 20 & echo $$; wait";
const NO_PROCESS: &str = "999999999";

#[derive(Clone, Copy, Debug)]
enum Tool {
    New,
    Old,
}

/// A home and slot folder of its own.
struct Sandbox(TempDir);

impl Sandbox {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn slot_file(&self, name: &str) -> PathBuf {
        self.0.path().join("slots").join(name)
    }

    fn wait_for_identity(&self, pid: Pid) {
        let start = Instant::now();
        while !self.has_identity(pid) {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
    }

    fn has_identity(&self, pid: Pid) -> bool {
        let Ok(text) = fs::read_to_string(self.slot_file(".ids/a-job")) else {
            return false;
        };
        let mut fields = text.split_whitespace();
        fields
            .next()
            .and_then(|word| word.parse().ok())
            .and_then(Pid::from_raw)
            == Some(pid)
            && fields.next().is_some()
    }

    fn check_list(&self, reader: Tool) {
        let list = String::from_utf8(self.run(reader, &["list"]).stdout).unwrap();
        assert!(list.starts_with("a-job pid="), "{reader:?}: {list}");
        assert!(list.ends_with(" note=- live\n"), "{reader:?}: {list}");
    }

    fn command(&self, tool: Tool) -> Command {
        let command = match tool {
            Tool::New => {
                let mut orch = Command::new(env!("CARGO_BIN_EXE_orch"));
                orch.arg("slot");
                orch
            }
            Tool::Old => Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/heavy-slot")),
        };
        self.configure(command)
    }

    fn configure(&self, mut command: Command) -> Command {
        command
            .env("HOME", self.0.path())
            .env("ORCH_HEAVY_SLOTS_DIR", self.0.path().join("slots"))
            .env("ORCH_HEAVY_SLOTS_MAX", "4")
            .env_remove("ORCH_CONFIG")
            .env_remove("ORCH_HEAVY_SLOTS_KILL_GRACE")
            .env_remove("ORCH_HEAVY_SLOTS_LONG_RUN");
        command
    }

    fn run(&self, tool: Tool, args: &[&str]) -> Output {
        output(self.command(tool).args(args))
    }

    fn take(&self, tool: Tool, name: &str, script: &str) -> Command {
        let mut command = self.command(tool);
        command
            .args(["take", name, "--wait-max", "2", "--", "sh", "-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Returns when the slot of the running job is published.
    fn start(&self, tool: Tool, script: &str) -> Taker {
        let mut taker = Taker::new(&mut self.take(tool, "a-job", script));
        assert!(taker.got_a_place());
        // Count takes the lock, which the taker holds until the slot is published.
        assert_eq!(self.run(Tool::New, &["count"]).stdout, b"1\n");
        taker
    }

    /// Starts all takers at once and returns how many run together.
    fn race(&self, tools: &[Tool], max: &str) -> usize {
        let mut takers: Vec<Taker> = tools
            .iter()
            .enumerate()
            .map(|(number, tool)| {
                let mut take = self.take(*tool, &format!("a-job{number}"), HOLD);
                Taker::new(take.env("ORCH_HEAVY_SLOTS_MAX", max))
            })
            .collect();
        // No job is released before every taker has its answer.
        let places: Vec<bool> = takers.iter_mut().map(Taker::got_a_place).collect();
        for ((taker, got_a_place), tool) in takers.into_iter().zip(&places).zip(tools) {
            taker.check_result(*got_a_place, *tool);
        }
        places.into_iter().filter(|it| *it).count()
    }
}

struct Taker {
    process: Child,
    output: Option<ChildStdout>,
    job: Option<Pid>,
}

impl Taker {
    fn new(command: &mut Command) -> Self {
        let mut process = command.spawn().unwrap();
        let output = process.stdout.take();
        Self {
            process,
            output,
            job: None,
        }
    }

    /// Waits for the first line of the job, or for the end of a taker without one.
    fn got_a_place(&mut self) -> bool {
        let out = self.output.take().unwrap();
        let line = within(move || {
            let mut line = String::new();
            BufReader::new(out).read_line(&mut line).unwrap();
            line
        });
        self.job = line.trim_end().parse().ok().and_then(Pid::from_raw);
        self.job.is_some()
    }

    fn check_result(mut self, got_a_place: bool, tool: Tool) {
        let mut messages = self.process.stderr.take().unwrap();
        let status = self.finish();
        let text = within(move || {
            let mut text = String::new();
            messages.read_to_string(&mut text).unwrap();
            text
        });
        let expected = if got_a_place { 0 } else { 75 };
        assert_eq!(status, expected, "{tool:?}: {text}");
    }

    fn signal(&self, signal: Signal) {
        kill_process(Pid::from_child(&self.process), signal).unwrap();
    }

    /// Returns the status and checks that the whole process group is gone.
    fn finish(mut self) -> i32 {
        drop(self.process.stdin.take());
        let status = wait(&mut self.process);
        if let Some(job) = self.job {
            assert_eq!(test_kill_process_group(job), Err(Errno::SRCH));
        }
        status.code().unwrap()
    }
}

impl Drop for Taker {
    fn drop(&mut self) {
        if matches!(self.process.try_wait(), Ok(None)) {
            self.signal(Signal::TERM);
            let _ = wait(&mut self.process);
        }
    }
}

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
fn signal_ends_every_process_of_the_job() {
    for (signal, status) in [(Signal::HUP, 129), (Signal::INT, 130), (Signal::TERM, 143)] {
        let sandbox = Sandbox::new();
        let taker = sandbox.start(Tool::New, PAIR);
        taker.signal(signal);
        assert_eq!(taker.finish(), status);
        assert!(!sandbox.slot_file("a-job").exists());
        let events = fs::read_to_string(sandbox.slot_file(".events")).unwrap();
        assert_eq!(events.lines().count(), 1);
        assert!(events.contains(&format!(" code={status} ")), "{events}");
    }
}

#[test]
fn job_that_ignores_term_is_killed() {
    let sandbox = Sandbox::new();
    let script = format!("trap '' TERM; {PAIR}");
    let mut take = sandbox.take(Tool::New, "a-job", &script);
    let mut taker = Taker::new(take.env("ORCH_HEAVY_SLOTS_KILL_GRACE", "0"));
    assert!(taker.got_a_place());
    taker.signal(Signal::TERM);
    assert_eq!(taker.finish(), 143);
}

#[test]
fn process_left_behind_by_the_job_is_ended() {
    let sandbox = Sandbox::new();
    let mut taker = Taker::new(&mut sandbox.take(Tool::New, "a-job", "sleep 20 & echo $$"));
    assert!(taker.got_a_place());
    assert_eq!(taker.finish(), 0);
}

#[test]
fn both_tools_stop_a_job() {
    for (holder, tool) in [
        (Tool::New, Tool::New),
        (Tool::New, Tool::Old),
        (Tool::Old, Tool::New),
    ] {
        let sandbox = Sandbox::new();
        let taker = sandbox.start(holder, PAIR);
        sandbox.wait_for_identity(taker.job.unwrap());
        let stop = sandbox.run(tool, &["stop", "a-job"]);
        assert!(stop.status.success(), "{tool:?}: {stop:?}");
        let steps = String::from_utf8(stop.stdout).unwrap();
        assert!(steps.contains("sent TERM to pid "), "{steps}");
        assert!(steps.ends_with("stopped; slot removed\n"), "{steps}");
        assert_eq!(taker.finish(), 143);
    }
}

#[test]
fn both_tools_list_the_same_slot() {
    for holder in [Tool::New, Tool::Old] {
        let sandbox = Sandbox::new();
        let taker = sandbox.start(holder, HOLD);
        sandbox.check_list(Tool::New);
        sandbox.check_list(Tool::Old);
        assert_eq!(taker.finish(), 0);
    }
}

#[test]
fn one_of_many_old_and_new_takers_gets_the_free_place() {
    let sandbox = Sandbox::new();
    let lock = sandbox.slot_file(".lock");
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("pid"), NO_PROCESS).unwrap();
    let tools = [Tool::Old, Tool::New].repeat(4);
    assert_eq!(sandbox.race(&tools, "1"), 1);
}

#[test]
fn two_rust_takers_share_one_place() {
    assert_eq!(Sandbox::new().race(&[Tool::New; 2], "1"), 1);
}

#[test]
fn twice_the_cap_of_takers_fills_every_place_once() {
    assert_eq!(Sandbox::new().race(&[Tool::New; 8], "4"), 4);
}

#[test]
fn old_scans_ignore_the_kernel_lock() {
    let s = Sandbox::new();
    fs::create_dir_all(s.slot_file("")).unwrap();
    let path = s.slot_file(".lock.rust");
    for pid in [std::process::id().to_string(), NO_PROCESS.to_owned()] {
        fs::write(&path, &pid).unwrap();
        assert_eq!(s.run(Tool::Old, &["count"]).stdout, b"0\n");
        assert_eq!(s.run(Tool::Old, &["list"]).stdout, b"");
        assert!(s.run(Tool::Old, &["prune"]).status.success());
        assert_eq!(fs::read_to_string(&path).unwrap(), pid);
    }
}

#[test]
fn exported_cap_keeps_the_configured_folder_for_both_tools() {
    let s = Sandbox::new();
    fs::create_dir_all(s.slot_file("")).unwrap();
    fs::write(s.slot_file("a-job"), std::process::id().to_string()).unwrap();
    let config = s.0.path().join("settings.toml");
    fs::write(
        &config,
        format!("[heavy_slots]\ndir = '{}'\n", s.slot_file("").display()),
    )
    .unwrap();
    for tool in [Tool::Old, Tool::New] {
        let result = output(
            s.command(tool)
                .env_remove("ORCH_HEAVY_SLOTS_DIR")
                .env("ORCH_CONFIG", &config)
                .arg("count"),
        );
        assert_eq!(result.stdout, b"1\n", "{tool:?}: {result:?}");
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
fn wait(child: &mut Child) -> ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if start.elapsed() > support::LIMIT {
            let _ = child.kill();
            panic!("pid {} timed out", child.id());
        }
        std::thread::yield_now();
    }
}

#[test]
fn fifo_note_does_not_block_list_or_admission() {
    let s = Sandbox::new();
    let taker = s.start(Tool::New, HOLD);
    let note = s.slot_file(".notes/a-job");
    fs::remove_file(&note).unwrap();
    assert!(output(Command::new("mkfifo").arg(&note)).status.success());
    let list = s.run(Tool::New, &["list"]);
    assert!(list.stdout.ends_with(b"note=- live\n"));
    let mut command = s.command(Tool::New);
    command.env("ORCH_HEAVY_SLOTS_MAX", "1").args([
        "take",
        "b-job",
        "--wait-max",
        "0",
        "--",
        "true",
    ]);
    assert_eq!(output(&mut command).status.code(), Some(75));
    assert_eq!(taker.finish(), 0);
}

fn inherited_ignore(launcher: &str, signal: &str) {
    let sandbox = Sandbox::new();
    let script = format!("kill -{signal} $$ && kill -{signal} $PPID && exit 42");
    let take = sandbox.take(Tool::New, "ignored-job", &script);
    let mut shell = Command::new("sh");
    shell
        .args(["-c", launcher, "sh"])
        .arg(take.get_program())
        .args(take.get_args());
    let result = output(&mut sandbox.configure(shell));
    assert_eq!(result.status.code(), Some(42), "{result:?}");
}

#[test]
fn nohup_keeps_hangup_ignored_in_taker_and_job() {
    inherited_ignore(r#"exec nohup "$@""#, "HUP");
}

#[test]
fn background_keeps_interrupt_ignored_in_taker_and_job() {
    inherited_ignore(r#""$@" & wait $!"#, "INT");
}

#[test]
fn ignored_signals_need_no_handler() {
    inherited_ignore(r#"trap '' HUP INT TERM; exec "$@""#, "TERM");
}
