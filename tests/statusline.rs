//! Claude prompt protocol.
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn prompt_and_sensors() {
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", home.path())
        .env("HERDR_PANE_ID", "w:p")
        .env("ORCH_STATUSLINE_BLOCKS", "context,context,bad")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(br#"{"session_id":"s","model":{"id":"opus"},"context_window":{"context_window_size":200000,"remaining_percentage":81,"current_usage":{"input_tokens":120000,"cache_creation_input_tokens":30000,"cache_read_input_tokens":40500}}}"#).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        b"\x1b[0;37m81%\x1b[0m \x1b[0;37m191k\x1b[0m\n"
    );
    for (key, value) in [
        ("s", "81"),
        ("s.tokens", "190500"),
        ("s.window", "200000"),
        ("s.model", "opus"),
        ("s.usage", r#"{"model":"opus"}"#),
        ("panes/w:p", "s"),
    ] {
        assert_eq!(
            fs::read_to_string(home.path().join(".claude/context-usage").join(key)).unwrap(),
            format!("{value}\n")
        );
    }
}

fn git(home: &std::path::Path, args: &[&str]) {
    let result = Command::new("git")
        .env_clear()
        .env("HOME", home)
        .current_dir(home)
        .args(args)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
}
fn line(home: &std::path::Path) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var_os("PATH").unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let data = serde_json::json!({"workspace":{"current_dir":home.join("subdir")}});
    writeln!(child.stdin.take().unwrap(), "{data}").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout).unwrap()
}
fn tracked(root: &std::path::Path) {
    git(root, &["init", "-q", "-b", "topic"]);
    fs::create_dir(root.join("subdir")).unwrap();
    git(
        root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.org",
            "commit",
            "--allow-empty",
            "-m",
            "test",
        ],
    );
    git(
        root,
        &[
            "remote",
            "add",
            "origin",
            "https://user:secret@github.com/test/shop.git",
        ],
    );
    git(root, &["config", "branch.topic.remote", "origin"]);
    git(root, &["config", "branch.topic.merge", "refs/heads/ü;a"]);
}
#[test]
fn cached_tracking_links_follow_git_changes() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    tracked(root);
    let first = line(root);
    assert!(!first.contains("secret"));
    assert!(first.contains("https://github.com/test/shop/tree/%C3%BC%3Ba"));
    assert_eq!(line(root), first);
    git(
        root,
        &[
            "remote",
            "set-url",
            "origin",
            "git@gitlab.com:test/shop.git",
        ],
    );
    assert!(line(root).contains("gitlab.com/test/shop/-/tree/"));
    git(root, &["switch", "-q", "-c", "second"]);
    let next = line(root);
    assert!(next.contains("second"));
    assert!(!next.contains("/tree/"));
}

#[test]
fn failed_publications_leave_no_temporary_files() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude/context-usage");
    fs::create_dir_all(dir.join("panes/w:p")).unwrap();
    fs::create_dir(dir.join("abc.usage")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", home.path())
        .env("HERDR_PANE_ID", "w:p")
        .env("ORCH_STATUSLINE_BLOCKS", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"session_id":"abc","cost":{"total_cost_usd":1}}"#)
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"\n");
    let messages = String::from_utf8(result.stderr).unwrap();
    for key in ["abc.usage", "panes/w:p"] {
        assert!(messages.contains(&format!(
            "statusline: cannot write {}",
            dir.join(key).display()
        )));
    }
    assert_eq!(fs::read_dir(dir.join("panes")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}

#[test]
fn links_follow_nested_includes_and_worktree_config() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    tracked(root);
    git(root, &["config", "extensions.worktreeConfig", "true"]);
    git(root, &["config", "--unset", "branch.topic.merge"]);
    git(root, &["config", "--worktree", "include.path", "../outer"]);
    fs::write(root.join("outer"), "[include]\npath = inner\n").unwrap();
    assert!(line(root).contains("github.com/test/shop"));
    fs::write(
        root.join("inner"),
        "[url \"https://gitlab.com/\"]\ninsteadOf = https://user:secret@github.com/\n",
    )
    .unwrap();
    assert!(line(root).contains("gitlab.com/test/shop"));
    fs::write(root.join("inner"), "").unwrap();
    assert!(line(root).contains("github.com/test/shop"));
    git(
        root,
        &[
            "config",
            "--worktree",
            "branch.topic.merge",
            "refs/heads/local",
        ],
    );
    assert!(line(root).contains("/tree/local"));
}
#[path = "statusline/links.rs"]
mod links;
#[path = "statusline/prompt.rs"]
mod prompt;
