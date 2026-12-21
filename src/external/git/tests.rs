use super::{Error, Result, capture, wait};
use std::time::Duration;
use subprocess::Exec;

#[test]
fn reports_deadline() -> Result<()> {
    let job = Exec::cmd("sleep").arg("2").start()?;
    assert!(matches!(
        wait(&job, Duration::from_millis(25)),
        Err(Error::GitTimeout)
    ));
    Ok(())
}

#[test]
fn kills_child_on_timeout() -> Result<()> {
    let job = Exec::cmd("sleep").arg("2").start()?;
    assert!(wait(&job, Duration::from_millis(25)).is_err());
    assert!(!job.wait()?.success());
    Ok(())
}

#[test]
fn captures_large_stdout_and_discards_stderr() -> Result<()> {
    let command = Exec::cmd("sh").args([
        "-c",
        "head -c 16777217 /dev/zero >&2 & head -c 16777217 /dev/zero; wait",
    ]);
    let (success, output) = capture(command, Duration::from_secs(5))?;
    assert!(success);
    assert_eq!(output.len(), 16 * 1024 * 1024 + 1);
    Ok(())
}
