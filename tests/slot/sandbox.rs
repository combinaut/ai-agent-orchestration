use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use rustix::process::Pid;
use tempfile::TempDir;

use super::support::output;
use super::taker::Taker;

/// Prints its process group, then holds its slot until its stdin is closed.
pub(super) const HOLD: &str = "echo $$; cat";
pub(super) const NO_PROCESS: &str = "999999999";

#[derive(Clone, Copy, Debug)]
pub(super) enum Tool {
    New,
    Alias,
}

/// A home and slot folder of its own.
pub(super) struct Sandbox(pub(super) TempDir);

impl Sandbox {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_orch"), dir.path().join("heavy-slot"))
            .unwrap();
        Self(dir)
    }

    pub(super) fn slot_file(&self, name: &str) -> PathBuf {
        self.0.path().join("slots").join(name)
    }

    pub(super) fn wait_for_identity(&self, pid: Pid) {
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

    pub(super) fn check_list(&self, reader: Tool) {
        let list = String::from_utf8(self.run(reader, &["list"]).stdout).unwrap();
        assert!(list.starts_with("a-job pid="), "{reader:?}: {list}");
        assert!(list.ends_with(" note=- live\n"), "{reader:?}: {list}");
    }

    pub(super) fn command(&self, tool: Tool) -> Command {
        let command = match tool {
            Tool::New => {
                let mut orch = Command::new(env!("CARGO_BIN_EXE_orch"));
                orch.arg("slot");
                orch
            }
            Tool::Alias => Command::new(self.0.path().join("heavy-slot")),
        };
        self.configure(command)
    }

    pub(super) fn configure(&self, mut command: Command) -> Command {
        command
            .env("HOME", self.0.path())
            .env_remove("ORCH_HOME")
            .env("ORCH_HEAVY_SLOTS_DIR", self.0.path().join("slots"))
            .env("ORCH_HEAVY_SLOTS_MAX", "4")
            .env_remove("ORCH_CONFIG")
            .env_remove("ORCH_HEAVY_SLOTS_KILL_GRACE")
            .env_remove("ORCH_HEAVY_SLOTS_LONG_RUN");
        command
    }

    pub(super) fn run(&self, tool: Tool, args: &[&str]) -> Output {
        output(self.command(tool).args(args))
    }

    pub(super) fn take(&self, tool: Tool, name: &str, script: &str) -> Command {
        let mut command = self.command(tool);
        command
            .args(["take", name, "--wait-max", "2", "--", "sh", "-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Returns when the slot of the running job is published.
    pub(super) fn start(&self, tool: Tool, script: &str) -> Taker {
        let mut taker = Taker::new(&mut self.take(tool, "a-job", script));
        assert!(taker.got_a_place());
        // Count takes the lock, which the taker holds until the slot is published.
        assert_eq!(self.run(Tool::New, &["count"]).stdout, b"1\n");
        taker
    }

    /// Starts all takers at once and returns how many run together.
    pub(super) fn race(&self, tools: &[Tool], max: &str) -> usize {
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
