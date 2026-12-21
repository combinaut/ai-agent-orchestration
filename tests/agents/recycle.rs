use super::{Result, Stdio, fs, ok, start::worker};
use std::io::Write;

pub(super) fn check() -> Result {
    let tmp = tempfile::tempdir()?;
    let config = tmp.path().join("policy.toml");
    fs::write(
        &config,
        "[recycle]\nworker_soft_tokens=100000000000000000000\nworker_hard_tokens=200000000000000000000\n",
    )?;
    let mut child = worker(tmp.path())?
        .env("ORCH_CONFIG", config)
        .args(["worker", "recycle"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all(br#"{"value":{"tokens":"200000000000000000000"}}"#)?;
    assert_eq!(ok(child.wait_with_output()?)?, "HANDOFF_CALL_BOUNDARY\n");
    Ok(())
}
