use super::*;
use crate::domain::guard::evaluate;

#[test]
fn system_inputs() {
    let system = System::new();
    assert_eq!(system.home(), env::home_dir().unwrap());
    assert_eq!(system.variable("HOME"), Some(env::var("HOME").unwrap()));
    assert_eq!(system.variable("ORCH_TEST_MISSING_VALUE"), None);
    assert_eq!(
        system.directory(Path::new(".")),
        Some(fs::canonicalize(".").unwrap())
    );
    assert_eq!(system.directory(Path::new("Cargo.toml")), None);
}
#[test]
fn file_inputs() {
    let system = System::new();
    assert!(matches!(system.file(Path::new("Cargo.toml"),8),Content::Text(s) if s == "[package"));
    assert!(matches!(system.file(Path::new("."), 8), Content::Special));
    assert!(matches!(
        system.file(Path::new("missing-guard-input"), 8),
        Content::Missing
    ));
    assert!(!system.expired());
    assert!(system.input_error().is_none());
}

#[test]
fn undecodable_scripts_and_messages() {
    let dir = env::temp_dir().join(format!("orch-input-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("invalid"), b"echo \xff\n").unwrap();
    fs::write(dir.join("binary"), b"\xff\0").unwrap();
    fs::write(dir.join("script"), b"#!/bin/sh\n\xff\0").unwrap();
    assert!(evaluate(&System::new(), "./binary", &dir).is_ok());
    for cmd in [
        "./script",
        "./invalid",
        "bash binary",
        "bash invalid",
        "cat invalid | sh",
        "git commit -F invalid",
        "bash < invalid",
    ] {
        assert!(evaluate(&System::new(), cmd, &dir).is_err(), "{cmd}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn git_output_must_decode() {
    let system = System::new();
    let cwd = Path::new(".");
    assert_eq!(
        system
            .git(cwd, &[], &["--version"])
            .split_whitespace()
            .next(),
        Some("git")
    );
    assert_eq!(
        system.git(cwd, &[], &["config", "--get", "orch.noSuchOption"]),
        ""
    );
    assert!(system.input_error().is_none());
    let value = format!("orch.example={}", "a".repeat(65537));
    assert_eq!(
        system.git(cwd, &["-c", &value], &["config", "--get", "orch.example"]),
        ""
    );
    assert_eq!(
        evaluate(&system, "echo ok", cwd).unwrap_err().to_string(),
        "Cannot read Git repository information."
    );
}

#[test]
fn child_output_limit() {
    let output = |len| {
        capture(
            Exec::cmd("cat")
                .stdin(vec![b'a'; len])
                .stderr(Redirection::Pipe),
            Duration::from_secs(3),
        )
    };
    assert_eq!(output(65536).unwrap().stdout.len(), 65536);
    assert!(output(65537).is_err());
}

#[test]
fn scan_deadline() {
    let mut system = System::new();
    system.start -= Duration::from_secs(5);
    assert!(system.expired());
}

#[test]
fn file_metadata_errors_are_distinct_from_absence() {
    let system = System::new();
    assert!(matches!(
        system.file(Path::new("Cargo.toml/child"), 8),
        Content::Special
    ));
}

#[test]
fn broken_repo_settings_fail_closed() {
    let dir = env::temp_dir().join(format!("orch-settings-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(".orchestration.toml"), "[guard").unwrap();
    assert!(System::new().big(&dir).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn combined_output_limit() {
    let job = Exec::cmd("sh")
        .args(["-c", "printf ok; cat >&2"])
        .stdin(vec![b'a'; 65535])
        .stderr(Redirection::Pipe);
    assert!(capture(job, Duration::from_secs(3)).is_err());
}
