//! Compares the executable with the Python guard in a temporary home.

#[test]
fn live_guard_contracts() {
    let status = std::process::Command::new("python3")
        .args([
            "-I",
            "-S",
            "tests/guard/live.py",
            env!("CARGO_BIN_EXE_orch"),
        ])
        .status()
        .unwrap();
    assert!(status.success());
}
