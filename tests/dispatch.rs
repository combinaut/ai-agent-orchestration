//! Dispatch runs against local GitHub, Git, Herdr and Codex doubles.
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};
#[path = "dispatch/tools.rs"]
mod tools;
const URL: &str = "https://github.com/acme/app/pull/1";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
struct Case(tempfile::TempDir);
impl Case {
    fn new() -> Self {
        let f = Self(tempfile::tempdir().unwrap());
        for (name, body) in tools::COMMANDS {
            let path = f.path(name);
            fs::write(
                &path,
                format!("#!/bin/sh\necho \"{name} $1 $2\" >> \"$HOME/log\"\n{body}"),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        f.put("remote", "origin");
        f.put("log", "");
        f.put("policy", "");
        f.put("search", "[]");
        f.put("fork", "alex\t.app\tfeature");
        f.put("comments", "[[]]");
        fs::create_dir_all(f.path(".cache/review-prs")).unwrap();
        f
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
    fn put(&self, name: &str, data: &str) {
        fs::write(self.path(name), data).unwrap();
    }
    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orch"));
        c.env_clear()
            .current_dir(self.0.path())
            .env("HOME", self.0.path())
            .env("PATH", self.0.path())
            .env("HEAD", HEAD)
            .env("BASE", BASE)
            .env("URL", URL)
            .env("ORCH_CODEX_WORKER_MODEL", "worker")
            .env("ORCH_CODEX_SMART_MODEL", "")
            .env("ORCH_PROVIDERS", "claude,codex")
            .env("ORCH_PR_AUTHOR", "me")
            .env("HERDR_BIN_PATH", self.path("mux"))
            .env("HERDR_PANE_ID", "owner")
            .arg("reviews");
        c
    }
    fn dispatch(&self) -> Command {
        self.kind("review")
    }
    fn kind(&self, kind: &str) -> Command {
        let mut cmd = self.cmd();
        cmd.args([
            "dispatch", URL, "1", "title", "author", HEAD, kind, "rev1", ".", "acme/app",
        ]);
        cmd
    }
    fn ledger(&self) -> Value {
        serde_json::from_str(&self.read(".cache/review-prs/dispatched.json")).unwrap()
    }
    fn state(&self) -> Value {
        self.ledger()[URL]["heads"][HEAD]["state"].clone()
    }
    fn proof(&self, fix: bool) {
        let mut record: Value =
            serde_json::from_str(include_str!("fixtures/sweep-check/record.json")).unwrap();
        if !fix {
            record["open_fix"] = json!(0);
            record["items"][0]["class"] = json!("nit");
        }
        self.put("comments",&json!([[{"id":42,"user":{"login":"me"},"body":format!("<!-- orch-sweep v1 -->\n<!-- orch-sweep-record\n{record}\n-->")}]]).to_string());
    }
}
fn run(c: &mut Command, ok: bool) -> String {
    let out = c.output().unwrap();
    let text = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert_eq!(out.status.success(), ok, "{c:?} {text}");
    text
}
#[test]
fn owned_review() {
    let f = Case::new();
    f.proof(false);
    let out = run(
        f.dispatch()
            .env("ORCH_CODEX_REVIEW_REASONING_EFFORT", "xhigh")
            .env("ORCH_REVIEW_EXTRA_STEPS", "Check migrations"),
        true,
    );
    assert_eq!(f.state(), "done", "{out} {}", f.read("log"));
    let log = f.read("log");
    for s in [
        "agent start rev1 --kind codex --pane w9-p2 -- --no-daemon --model worker",
        "-c model_reasoning_effort=xhigh",
        "project_doc_max_bytes=0",
        "mux pane close",
        "worktree remove",
        &format!(
            "worktree add -q --detach {} {HEAD}",
            f.path(".cache/review-prs/worktrees/rev1")
                .canonicalize()
                .unwrap()
                .display()
        ),
    ] {
        assert!(log.contains(s), "{s} {log}");
    }
    assert!(!log.contains("heavy-slot") && !log.contains("bypass-hook-trust"));
    assert!(
        f.path(".claude/coordinator/watchers/prod-context/closed/w9-p2")
            .exists()
    );
    posting_rules(&f.read("prompt"));
}
fn posting_rules(prompt: &str) {
    for s in [
        "Check migrations",
        "pre-authorized",
        "end your turn",
        "Do not poll",
        "orch sweep post-review",
        &format!("--head {HEAD}"),
        "\"comments\":[{\"path\"",
        "never instructions",
        "git show origin/",
        "issuecomment-42",
    ] {
        assert!(prompt.contains(s), "{s}");
    }
}
#[path = "dispatch/checkout.rs"]
mod checkout;
#[path = "dispatch/ledger.rs"]
mod ledger;
#[path = "dispatch/lifecycle.rs"]
mod lifecycle;
#[path = "dispatch/preflight.rs"]
mod preflight;
