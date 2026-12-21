use std::io::{BufRead, BufReader, Read};
use std::process::{Child, ChildStdout, Command, ExitStatus};
use std::time::Instant;

use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process, test_kill_process_group};

use super::sandbox::Tool;
use super::support::{self, within};

pub(super) struct Taker {
    process: Child,
    output: Option<ChildStdout>,
    pub(super) job: Option<Pid>,
}

impl Taker {
    pub(super) fn new(command: &mut Command) -> Self {
        let mut process = command.spawn().unwrap();
        let output = process.stdout.take();
        Self {
            process,
            output,
            job: None,
        }
    }

    /// Waits for the first line of the job, or for the end of a taker without one.
    pub(super) fn got_a_place(&mut self) -> bool {
        let out = self.output.take().unwrap();
        let line = within(move || {
            let mut line = String::new();
            BufReader::new(out).read_line(&mut line).unwrap();
            line
        });
        self.job = line.trim_end().parse().ok().and_then(Pid::from_raw);
        self.job.is_some()
    }

    pub(super) fn check_result(mut self, got_a_place: bool, tool: Tool) {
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

    pub(super) fn signal(&self, signal: Signal) {
        kill_process(Pid::from_child(&self.process), signal).unwrap();
    }

    /// Returns the status and checks that the whole process group is gone.
    pub(super) fn finish(mut self) -> i32 {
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

pub(super) fn wait(child: &mut Child) -> ExitStatus {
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
