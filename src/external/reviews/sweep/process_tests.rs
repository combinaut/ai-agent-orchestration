use super::*;
use rustix::process::{Pid, test_kill_process};
use std::sync::atomic::AtomicUsize;
use subprocess::Exec;

fn pool(signal: &AtomicUsize) -> Pool<'_> {
    Pool {
        runtime: "claude",
        model: "test",
        folder: Path::new("."),
        concurrency: 1,
        timeout: Duration::from_secs(3),
        deadline: Instant::now() + Duration::from_secs(6),
        retries: 1.into(),
        signal,
        failed: false.into(),
    }
}
#[test]
fn background_children_stop_with_agent() {
    let signal = AtomicUsize::new(0);
    let pool = pool(&signal);
    for mode in ["wait", "closed", "open"] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("pid");
        let mut child = background(mode, &path);
        let timeout = if mode == "wait" {
            Duration::from_millis(300)
        } else {
            pool.timeout
        };
        let result = collect(&pool, &mut child, Instant::now() + timeout);
        stop_group(&child);
        child.wait().unwrap();
        assert_descendant_gone(mode, &path);
        if mode == "wait" {
            assert!(result.unwrap_err().contains("timed out"));
        } else {
            assert_eq!(result.unwrap(), b"answer");
        }
    }
}

fn assert_descendant_gone(mode: &str, path: &Path) {
    let raw = fs::read_to_string(path).unwrap();
    let pid = Pid::from_raw(raw.trim().parse().unwrap()).unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let status = test_kill_process(pid);
        if status == Err(rustix::io::Errno::SRCH) {
            return;
        }
        assert!(
            Instant::now() < end,
            "{mode}: pid {pid} remains: {status:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn late_output_across_poll_intervals() {
    let signal = AtomicUsize::new(0);
    let pool = pool(&signal);
    let (rx, mut tx) = std::io::pipe().unwrap();
    let mut child = Exec::cmd("/bin/cat")
        .stdin(std::fs::File::from(std::os::fd::OwnedFd::from(rx)))
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .setpgid()
        .start()
        .unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            use std::io::Write;
            std::thread::sleep(TICK * 3);
            tx.write_all(b"answer").unwrap();
        });
        assert_eq!(
            collect(&pool, &mut child, pool.deadline).unwrap(),
            b"answer"
        );
    });
}

fn background(mode: &str, path: &Path) -> subprocess::Job {
    let script = r#"
        if [ "$1" = closed ]; then /bin/sleep 30 >/dev/null 2>&1 & else /bin/sleep 30 & fi
        echo $! > "$2"
        if [ "$1" = wait ]; then wait; else printf answer; fi"#;
    Exec::cmd("/bin/sh")
        .args(["-c", script, "sh", mode])
        .arg(path)
        .stdin(Redirection::Null)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .setpgid()
        .start()
        .unwrap()
}
