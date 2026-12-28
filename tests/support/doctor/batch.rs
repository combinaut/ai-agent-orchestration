use super::*;
#[test]
fn batch_continues_after_failure() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fake(home, "first", "exit 3");
    fake(home, "second", "echo second finished");
    let mut file = tempfile::tempfile().unwrap();
    let plan = serde_json::json!([
        [home.join("first"), "update"],
        [home.join("second"), "update"]
    ]);
    serde_json::to_writer(&file, &plan).unwrap();
    std::io::Seek::rewind(&mut file).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .arg("doctor-batch")
        .stdin(file)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let log = String::from_utf8(out.stdout).unwrap();
    assert!(
        log.contains("[exit 3]") && log.contains("second finished\n[exit 0]"),
        "{log}"
    );
}
