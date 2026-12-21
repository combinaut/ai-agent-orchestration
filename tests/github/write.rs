use super::{ExitCode, Value, env, fs, sandbox};
use serde_json::json;

pub(super) fn run() {
    permission_denial_is_terminal();
    cooldown_exceeding_timeout_fails_fast();
    missing_holder_preserves_success();
}

pub(super) fn deny() -> ExitCode {
    eprintln!(
        "< HTTP/2 403\n< Content-Type: application/json\n\n{{\"message\":\"Resource not accessible by integration\"}}\n* Request took 1ms\ngh: Resource not accessible by integration (HTTP 403)"
    );
    ExitCode::FAILURE
}

pub(super) fn remove_holder() -> ExitCode {
    let dir = std::path::PathBuf::from(env::var_os("GITHUB_POLL_STATE_DIR").unwrap());
    fs::remove_file(dir.join("github-write-holder.json")).unwrap();
    println!("created");
    ExitCode::SUCCESS
}

fn permission_denial_is_terminal() {
    let root = tempfile::tempdir().unwrap();
    let result = sandbox(root.path())
        .env("FAKE_GH", "denied")
        .args(["write", "--timeout", "5", "api", "--method", "POST", "test"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let data: Value =
        serde_json::from_slice(&fs::read(root.path().join("github.json")).unwrap()).unwrap();
    assert_eq!(data["callers"]["github_write.py"]["started"], 1);
    assert_eq!(data["callers"]["github_write.py"]["limited"], 0);
    assert_eq!(data["until"], 0);
    assert_eq!(
        result.stderr,
        b"gh: Resource not accessible by integration (HTTP 403)\n"
    );
}

fn cooldown_exceeding_timeout_fails_fast() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("github.json");
    let state = json!({"until": jiff::Timestamp::now().as_second() + 120}).to_string();
    fs::write(&path, &state).unwrap();
    let result = sandbox(root.path())
        .args(["write", "--timeout", "2.5", "api"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(stderr.contains("GitHub write cooldown needs"), "{stderr}");
    assert!(stderr.contains("caller timeout would expire"), "{stderr}");
    assert_eq!(fs::read_to_string(path).unwrap(), state);
    assert!(!root.path().join("holder.json").exists());
}

fn missing_holder_preserves_success() {
    let root = tempfile::tempdir().unwrap();
    let result = sandbox(root.path())
        .env("FAKE_GH", "remove-holder")
        .args(["write", "--timeout", "5", "api", "--method", "POST", "test"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(result.stdout, b"created\n");
}
