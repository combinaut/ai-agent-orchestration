//! Review commands use isolated GitHub and Herdr executables.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::symlink,
    path::Path,
    process::{Command, Stdio},
};
const URL: &str = "https://github.com/acme/app/pull/1";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
fn main() {
    if env::var_os("FAKE_REVIEW").is_some() {
        fake();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    for name in ["gh", "herdr"] {
        symlink(env::current_exe().unwrap(), dir.join(name)).unwrap();
    }
    let result = cmd(dir)
        .args(["gate", "record-author", URL, "--head", HEAD])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let file = String::from_utf8(result.stdout).unwrap();
    let data: Value = serde_json::from_slice(&fs::read(file.trim()).unwrap()).unwrap();
    assert_eq!(data["authors"][0]["session"], "reviewer");
    post(dir);
}
fn cmd(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .current_dir(home)
        .env("HOME", home)
        .env("PATH", home)
        .env("FAKE_REVIEW", "1")
        .env("HERDR_PANE_ID", "test");
    cmd
}
fn fake() {
    match env::args().nth(1).unwrap().as_str() {
        "agent" => println!(
            "{}",
            json!({"result":{"agent":{"agent":"codex","agent_session":{"value":"reviewer"}}}})
        ),
        "pr" => println!("{}", json!({"url":URL,"headRefOid":HEAD})),
        "api" => {
            let body: Value = serde_json::from_reader(std::io::stdin()).unwrap();
            assert_eq!(body["commit_id"], HEAD);
            assert_eq!(
                body["body"],
                "test\n\nSent by Codex\n\n*(Generated using Codex)*"
            );
            println!("{}", json!({"html_url":"posted"}));
        }
        _ => panic!(),
    }
}
fn post(dir: &Path) {
    let mut child = cmd(dir)
        .env("GITHUB_POLL_STATE_DIR", dir.join("other"))
        .args([
            "sweep",
            "post-review",
            "--pr",
            URL,
            "--head",
            HEAD,
            "--event",
            "COMMENT",
            "--input",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"body":"test"}"#)
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(result.stdout, b"REVIEW COMMENT posted\n");
}
