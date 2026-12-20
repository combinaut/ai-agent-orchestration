//! Checks `orch slot` with real jobs, next to the old heavy-slot.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Output, Stdio};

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

    fn command(&self, tool: Tool) -> Command {
        let mut command = match tool {
            Tool::New => {
                let mut orch = Command::new(env!("CARGO_BIN_EXE_orch"));
                orch.arg("slot");
                orch
            }
            Tool::Old => Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/heavy-slot")),
        };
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
        self.command(tool).args(args).output().unwrap()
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
        for ((mut taker, got_a_place), tool) in takers.into_iter().zip(&places).zip(tools) {
            let mut messages = taker.process.stderr.take().unwrap();
            let status = taker.finish();
            let mut text = String::new();
            messages.read_to_string(&mut text).unwrap();
            let expected = if *got_a_place { 0 } else { 75 };
            assert_eq!(status, expected, "{tool:?}: {text}");
        }
        places.into_iter().filter(|it| *it).count()
    }
}

struct Taker {
    process: Child,
    output: BufReader<ChildStdout>,
    job: Option<Pid>,
}

impl Taker {
    fn new(command: &mut Command) -> Self {
        let mut process = command.spawn().unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        Self {
            process,
            output,
            job: None,
        }
    }

    /// Waits for the first line of the job, or for the end of a taker without one.
    fn got_a_place(&mut self) -> bool {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        self.job = line.trim_end().parse().ok().and_then(Pid::from_raw);
        self.job.is_some()
    }

    fn signal(&self, signal: Signal) {
        kill_process(Pid::from_child(&self.process), signal).unwrap();
    }

    /// Returns the status and checks that the whole process group is gone.
    fn finish(mut self) -> i32 {
        drop(self.process.stdin.take());
        let status = self.process.wait().unwrap();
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
            let _ = self.process.wait();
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
        let output = take.wait_with_output().unwrap();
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
    for tool in [Tool::New, Tool::Old] {
        let sandbox = Sandbox::new();
        let taker = sandbox.start(Tool::New, PAIR);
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
        for reader in [Tool::New, Tool::Old] {
            let list = sandbox.run(reader, &["list"]).stdout;
            let list = String::from_utf8(list).unwrap();
            assert!(list.starts_with("a-job pid="), "{reader:?}: {list}");
            assert!(list.ends_with(" note=- live\n"), "{reader:?}: {list}");
        }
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
fn twice_the_cap_of_takers_fills_every_place_once() {
    assert_eq!(Sandbox::new().race(&[Tool::New; 8], "4"), 4);
}
