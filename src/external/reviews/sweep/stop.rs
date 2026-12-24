use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};
use std::time::{Duration, Instant};
use subprocess::Job;

const GRACE: Duration = Duration::from_secs(5);

pub(super) fn stop_group(child: &Job) {
    terminate(child, GRACE);
}

fn terminate(child: &Job, grace: Duration) {
    let Some(id) = i32::try_from(child.pid()).ok().and_then(Pid::from_raw) else {
        return;
    };
    let until = Instant::now() + grace;
    if kill_process_group(id, Signal::TERM).is_err() {
        return;
    }
    loop {
        child.poll();
        if test_kill_process_group(id).is_err() {
            return;
        }
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = kill_process_group(id, Signal::KILL);
            return;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(20)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signal_hook::{consts::SIGTERM, iterator::Signals};
    use std::io::{BufRead, BufReader};
    use subprocess::{Exec, ExecExt, Redirection};

    const AGENT: &str = "ORCH_TEST_SWEEP_AGENT";

    fn run_agent(mode: &str) {
        let mut signals = Signals::new([SIGTERM]).unwrap();
        println!("\nready");
        for signal in signals.forever() {
            if signal == SIGTERM && mode == "graceful" {
                return;
            }
        }
    }

    fn agent(mode: &str) -> Job {
        let mut job = Exec::cmd(std::env::current_exe().unwrap())
            .env_clear()
            .env(AGENT, mode)
            .args(["--nocapture", "sweep::stop::tests::term_allows_cleanup"])
            .setpgid()
            .stdout(Redirection::Pipe)
            .start()
            .unwrap();
        let output = BufReader::new(job.stdout.as_mut().unwrap());
        assert!(output.lines().any(|line| line.unwrap() == "ready"));
        job
    }

    #[test]
    fn term_allows_cleanup_and_kill_bounds_unresponsive_agents() {
        if let Ok(mode) = std::env::var(AGENT) {
            run_agent(&mode);
            return;
        }
        let graceful = agent("graceful");
        stop_group(&graceful);
        assert!(graceful.wait_timeout(GRACE).unwrap().unwrap().success());
        let stubborn = agent("stubborn");
        terminate(&stubborn, Duration::from_millis(30));
        assert_eq!(
            stubborn.wait_timeout(GRACE).unwrap().unwrap().signal(),
            Some(signal_hook::consts::SIGKILL)
        );
        assert!(GRACE <= Duration::from_secs(5));
    }
}
