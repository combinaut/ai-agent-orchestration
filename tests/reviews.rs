//! Review commands use isolated GitHub and Herdr executables.
#[path = "reviews/acceptance.rs"]
mod acceptance;
#[path = "reviews/approval.rs"]
mod approval;
#[path = "reviews/deadlines.rs"]
mod deadlines;
#[path = "reviews/fixture.rs"]
mod fixture;
#[path = "reviews/sweep.rs"]
mod sweep;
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
    if env::var_os("CASE").is_some() {
        if matches!(env::args().nth(1).as_deref(), Some("exec" | "-p")) {
            sweep::agent();
            return;
        }
        fixture::fake();
        return;
    }
    if env::args().any(|a| a == "--list") {
        if !env::args().any(|a| a == "--ignored") {
            println!("main: test");
        }
        return;
    }
    if env::var_os("FAKE_REVIEW").is_some() {
        fake();
        return;
    }
    if env::args().nth(1).as_deref() == Some("--sweep-parity") {
        return sweep::parity::run();
    }
    run_suite();
}

fn run_suite() {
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
    let result = cmd(dir)
        .env("GITHUB_POLL_STATE_DIR", dir.join("html"))
        .env("FAKE_REVIEW", "html")
        .args(["reviews", "list", "--repo", "acme/app"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("gh api graphql returned invalid JSON")
    );
    let result = cmd(dir)
        .args(["reviews", "dispatch-queue", "--repo", "acme/app"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&result.stderr).contains("~/.orch/settings.toml"));
    gate(dir);
    post(dir);
    deadlines::run();
    acceptance::run();
    approval::run();
    sweep::run();
}
fn gate(dir: &Path) {
    let state = dir.join("gate");
    let result = cmd(dir)
        .env("GITHUB_POLL_STATE_DIR", &state)
        .args(["gate", "check", URL])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("no independent recorded approval"));
    let data: Value =
        serde_json::from_slice(&fs::read(state.join("github.json")).unwrap()).unwrap();
    assert_eq!(data["callers"]["orch_gate.py"]["started"], 1);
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
    if env::var("FAKE_REVIEW").unwrap() == "html" {
        println!("<html>");
        return;
    }
    match env::args().nth(1).unwrap().as_str() {
        "agent" => println!(
            "{}",
            json!({"result":{"agent":{"agent":"codex","agent_session":{"value":"reviewer"}}}})
        ),
        "pr" => {
            assert!(env::var_os("GITHUB_POLL_HOLDER").is_some());
            println!("{}", json!({"url":URL,"headRefOid":HEAD,"baseRefOid":HEAD}));
        }
        "api" if env::args().nth(2).as_deref() == Some("user") => {
            println!("{}", json!({"login":"me"}));
        }
        "api" if env::args().nth(2).unwrap().contains("/git/trees/") => {
            assert!(env::var_os("GITHUB_POLL_HOLDER").is_none());
            println!("{}", json!({"tree":[]}));
        }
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
