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
    use std::io::Read;
    use subprocess::{Exec, ExecExt, Redirection};
    fn agent(handler: &str) -> Job {
        let script = format!("trap '{handler}' TERM; printf x; while read line; do :; done");
        let mut job = Exec::cmd("/bin/sh")
            .env_clear()
            .arg("-c")
            .arg(script)
            .setpgid()
            .stdin(Redirection::Pipe)
            .stdout(Redirection::Pipe)
            .start()
            .unwrap();
        if let Err(e) = job.stdout.as_mut().unwrap().read_exact(&mut [0]) {
            panic!(
                "agent handshake failed {e}, status {:?}",
                job.wait_timeout(GRACE)
            );
        }
        job
    }
    #[test]
    fn term_allows_cleanup_and_kill_bounds_unresponsive_agents() {
        let graceful = agent("exit 0");
        stop_group(&graceful);
        assert!(graceful.wait_timeout(GRACE).unwrap().unwrap().success());
        let stubborn = agent("");
        terminate(&stubborn, Duration::from_millis(30));
        assert_eq!(
            stubborn.wait_timeout(GRACE).unwrap().unwrap().signal(),
            Some(signal_hook::consts::SIGKILL)
        );
        assert!(GRACE <= Duration::from_secs(5));
    }
}
