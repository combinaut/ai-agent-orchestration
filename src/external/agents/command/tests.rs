use super::{Client, STDERR_LIMIT};
use crate::domain::agents::Herdr;

fn shell() -> Client {
    Client {
        bin: "/bin/sh".into(),
        deadline: None,
        limit: std::time::Duration::from_secs(60),
    }
}

#[test]
fn shell_uses_the_fixture_timeout() {
    assert_eq!(shell().timeout(), std::time::Duration::from_secs(60));
}

#[test]
fn command_paths_drain_stderr_and_report_a_bounded_reason() {
    let client = shell();
    let noisy = "printf 'Herdr refused: %100000s trailer' '' >&2";
    client.run_quiet(&["-c", noisy]).unwrap();
    let args = ["-c", &format!("{noisy}; exit 7")];
    for error in [
        client.run_quiet(&args).unwrap_err(),
        client.query(&args).unwrap_err(),
    ] {
        let error = error.to_string();
        assert!(error.contains("7: Herdr refused"), "{error}");
        assert!(!error.contains("trailer"));
        assert!(error.len() <= STDERR_LIMIT + 64);
        assert!(error.ends_with('…'));
    }
}

#[test]
fn command_paths_report_the_structured_herdr_reason() {
    let client = shell();
    let body = r#"{"error":{"code":"agent_not_ready","message":"blocked during startup"}}"#;
    for redirect in ["", " >&2"] {
        let cmd = format!("printf '%s' '{body}'{redirect}; exit 1");
        check_structured_reason(&client, &cmd);
    }
}

fn check_structured_reason(client: &Client, cmd: &str) {
    let args = ["-c", cmd];
    for error in [
        client.run_quiet(&args).unwrap_err(),
        client.query(&args).unwrap_err(),
    ] {
        assert!(error.herdr_code("agent_not_ready"), "{error}");
        assert_eq!(
            error.to_string(),
            "command failed: exit code 1: blocked during startup"
        );
    }
}
