use super::*;
use std::{process::Command, thread};

const OUTPUT_LIMIT: usize = 16 * 1024 * 1024;
const PROBE_DEADLINE: Duration = Duration::from_millis(200);
const TEST_DEADLINE: Duration = Duration::from_secs(2);
const WATCHDOG: &str = "(exec >/dev/null 2>&1; sleep 3; kill -KILL -\"$$\") &";

fn assert_times_out(script: &str) {
    let script = format!("{WATCHDOG}\n{script}");
    let start = Instant::now();
    let error = execute(Exec::cmd("/bin/sh").args(["-c", &script]), PROBE_DEADLINE).unwrap_err();
    assert!(
        start.elapsed() < TEST_DEADLINE,
        "probe outlived the test deadline"
    );
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
}

#[test]
fn stuck_probe_times_out() {
    assert_times_out("exec sleep 4");
}

#[test]
fn probe_without_pipes_still_times_out() {
    assert_times_out("exec >&- 2>&-; exec sleep 4");
}

#[test]
fn descendant_holding_a_pipe_still_times_out() {
    assert_times_out("sleep 4 & exit 0");
}

#[test]
fn timeout_kills_descendant_after_its_parent_exits() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("descendant");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let reader = Exec::cmd("/bin/sh")
        .args(["-c", r#"exec cat < "$1""#, "reader"])
        .arg(&fifo);
    let script = format!(
        r#"{WATCHDOG}
(printf x >&3; exec sleep 4) 3> "$1" & exit 0"#
    );
    let probe = Exec::cmd("/bin/sh")
        .args(["-c", &script, "probe"])
        .arg(&fifo);

    let (result, pipe) = thread::scope(|scope| {
        let read_pipe = scope.spawn(|| execute(reader, TEST_DEADLINE));
        (execute(probe, PROBE_DEADLINE), read_pipe.join().unwrap())
    });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert_eq!(pipe.unwrap().stdout, b"x");
}

#[test]
fn drains_both_pipes() {
    let result = run("/bin/sh", |command| {
        command.args([
            "-c",
            "head -c 1048576 /dev/zero & head -c 1048576 /dev/zero >&2 & wait",
        ])
    })
    .unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, vec![0; 1_048_576]);
    assert_eq!(result.stderr, vec![0; 1_048_576]);
}

fn output_probe(bytes: usize, stream: &str) -> io::Result<Output> {
    run("/bin/sh", |command| {
        command.args(["-c", &format!("head -c {bytes} /dev/zero {stream}")])
    })
}

#[test]
fn accepts_exact_limit_on_each_pipe() {
    let result = run("/bin/sh", |command| {
        command.args([
            "-c",
            &format!("head -c {OUTPUT_LIMIT} /dev/zero; head -c {OUTPUT_LIMIT} /dev/zero >&2"),
        ])
    })
    .unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, vec![0; OUTPUT_LIMIT]);
    assert_eq!(result.stderr, vec![0; OUTPUT_LIMIT]);
}

#[test]
fn rejects_one_byte_over_on_each_pipe() {
    for stream in ["", ">&2"] {
        let error = output_probe(OUTPUT_LIMIT + 1, stream).unwrap_err();
        assert!(error.to_string().contains("probe output exceeds 16 MiB"));
    }
}

#[test]
fn endless_output_hits_the_cap() {
    let error = run("/bin/sh", |command| {
        command.args(["-c", "exec cat /dev/zero"])
    })
    .unwrap_err();
    assert!(error.to_string().contains("probe output exceeds 16 MiB"));
}

#[test]
fn closing_probes_stops_the_group_and_refuses_more() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("ready");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let probes = Probes::default();
    let command = Exec::cmd("/bin/sh")
        .args(["-c", r#"echo ready > "$1"; exec sleep 30"#, "probe"])
        .arg(&fifo);
    thread::scope(|scope| {
        let child = scope.spawn(|| probes.run(command, Duration::from_secs(5)));
        let read = run("cat", |c| c.arg(&fifo)).unwrap();
        assert_eq!(read.stdout, b"ready\n");
        probes.close();
        assert!(!child.join().unwrap().unwrap().status.success());
    });
    assert!(probes.run(Exec::cmd("true"), TEST_DEADLINE).is_err());
}

#[test]
fn probe_limit_rejects_overflow_and_close_stops_all_groups() {
    let probes = Probes::default();
    let mut jobs: Vec<_> = (0..PROBE_LIMIT)
        .map(|_| probes.start(Exec::cmd("sleep").arg("10")).unwrap())
        .collect();
    assert!(probes.start(Exec::cmd("true")).is_err());
    probes.close();
    for (job, _) in &mut jobs {
        assert!(!job.wait().unwrap().success());
    }
}
