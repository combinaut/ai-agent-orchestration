use super::{DIRECT, Kit};
use std::{fs, io::Write, os::unix::fs::MetadataExt, process::Stdio};

fn tool_batch(kit: &Kit, log: Stdio) -> String {
    let exe = kit.exe.canonicalize().unwrap();
    let metadata = exe.metadata().unwrap();
    let repo = kit.dir.path().canonicalize().unwrap();
    let identity = format!(
        "{}:{}:{}:{}",
        metadata.dev(),
        metadata.ino(),
        exe.display(),
        repo.display()
    );
    let request = serde_json::json!({
        "tag": "v99.0.0",
        "identity": identity,
        "tools": [["/fixture/tool", "update"]]
    });
    let mut child = kit
        .command("run-popup")
        .env("ORCH_REPO_PATH", repo)
        .stdin(Stdio::piped())
        .stdout(log)
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn tool_batch_busy_and_failure_have_distinct_messages() {
    let kit = Kit::new(DIRECT);
    fs::create_dir_all(kit.file(".local/state/orch-doctor")).unwrap();
    let lock = fs::File::create(kit.file(".local/state/orch-doctor/updates.lock")).unwrap();
    lock.lock().unwrap();
    let busy = tool_batch(&kit, Stdio::piped());
    assert!(!busy.contains("Coordinator notice"), "{busy}");
    let failed = tool_batch(&Kit::new(DIRECT), Stdio::piped());
    assert!(
        busy.contains("Another tool update batch is running."),
        "{busy}"
    );
    assert!(
        failed.contains("Tool updates failed. See the Doctor update log."),
        "{failed}"
    );
}

#[test]
fn broken_popup_log_does_not_stop_refresh_or_notification() {
    let kit = Kit::new(DIRECT);
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    tool_batch(&kit, writer.into());
    assert!(kit.calls().ends_with("refreshed\n"));
    assert!(kit.file(".claude/coordinator/notes.md").exists());
}
