use super::*;
use read_only::seed_aged_question;
#[test]
fn parked_and_cancelled_questions_leave_the_record_intact() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    let file = seed_aged_question(&paths);
    let agent = json!({"pane_id":"p3","workspace_id":"w3","agent":"claude","agent_status":"idle"});
    let bin = home.path().join("fake-herdr");
    let ctx = questions::remote::Context::for_test(&paths, bin.display().to_string());
    let dir = paths.claude.root().join("coordinator/status");
    fs::create_dir_all(&dir).unwrap();
    let status = dir.join("workspace-w3.md");
    fs::write(&status, "Paused: parked workspace=w3\n").unwrap();
    assert_eq!(
        ctx.checks().read(&paths, &agent).unwrap(),
        Vec::<String>::new()
    );
    fs::write(status, "Active\n").unwrap();
    fs::write(&bin, "#!/bin/sh\nprintf '───\\n❯ draft\\n───\\n'\n").unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        ctx.checks().read(&paths, &agent).unwrap(),
        Vec::<String>::new()
    );
    assert!(file.exists());
}

#[test]
fn exhausted_pane_checks_report_unavailability() {
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    seed_aged_question(&paths);
    let agent = json!({"pane_id":"p3","workspace_id":"w3","agent":"claude","agent_status":"done"});
    let ctx = questions::remote::Context::for_test(&paths, "/usr/bin/true".into());
    let mut checks = ctx.checks();
    for _ in 0..8 {
        assert_eq!(checks.read(&paths, &agent).unwrap(), ["Proceed?"]);
    }
    assert_eq!(
        checks.read(&paths, &agent).unwrap_err().kind(),
        std::io::ErrorKind::TimedOut
    );
    assert_eq!(ctx.checks().read(&paths, &agent).unwrap(), ["Proceed?"]);
}
