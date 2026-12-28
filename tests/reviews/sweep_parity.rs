use super::*;
use sha2::{Digest, Sha256};
#[path = "checkout.rs"]
mod checkout;

pub(crate) fn run() {
    checkout::checkout();
    workers();
    publication();
    retries();
}
fn workers() {
    let mut r = Repo::new();
    let path = "/sessions/worker.jsonl";
    for (kind, prefix, key) in [("agy", "agy-pane", "test"), ("pi", "pi-session", path)] {
        r.f.data["agent"] = json!({"agent":kind,"pane_id":"test"});
        if kind == "pi" {
            r.f.data["agent"]["agent_session"] = json!({"kind":"path","value":path});
            fs::write(r.path.join("lib/fix.txt"), "fix").unwrap();
            git(&r.path, &["add", "."]);
            git(&r.path, &["commit", "-qm", "fix"]);
            r.head = git(&r.path, &["rev-parse", "HEAD"]);
        }
        sweep_claude(&r);
        let data = r.read();
        assert_eq!(data["runtime"], "claude");
        assert_eq!(data["base"], r.base);
        assert_eq!(data["kind"], "full");
        if kind == "pi" {
            let plan = data["plan"].to_string();
            assert!(
                ["lib/fix.txt", "lib/latin.txt", "*.txt"]
                    .iter()
                    .all(|name| plan.contains(name)),
                "{plan}"
            );
        }
        r.attest(
            &format!("{prefix}-{}", hex::encode(Sha256::digest(key))),
            0,
            false,
        );
    }
}
fn publication() {
    for (key, status, reason) in [
        ("OVERSIZE", 5, "GitHub allows 65536"),
        ("POST", 6, "posting the sweep comment failed"),
    ] {
        let mut r = Repo::new();
        r.f.data["failure"] = json!("offline");
        let out = r
            .command()
            .env(key, "1")
            .arg("--record")
            .arg(r.record())
            .output()
            .unwrap();
        assert!(r.f.assert(out, status).contains(reason));
        assert_eq!(r.f.root.path().join("post").exists(), key == "POST");
        assert_eq!(r.read()["head"], r.head);
    }
}
fn retries() {
    for stall in [false, true] {
        let r = Repo::new();
        let mut cmd = r.command();
        cmd.args([
            "--concurrency",
            "1",
            "--no-comment",
            "--agent-timeout",
            "1",
            "--record",
        ])
        .arg(r.record())
        .env("FIRST_FAILURE", "1");
        if stall {
            cmd.env("STALL", "1");
        }
        let out = r.f.assert(cmd.output().unwrap(), 4);
        assert_eq!(out.contains("timed out"), stall, "{out}");
        assert_eq!(
            fs::read_to_string(r.f.root.path().join("roles")).unwrap(),
            "sweep-comments\nsweep-comments\n"
        );
        assert!(!r.record().exists());
    }
    missing_codex();
}
fn missing_codex() {
    let r = Repo::new();
    fs::remove_file(r.f.root.path().join("codex")).unwrap();
    let out = r
        .command()
        .args(["--runtime", "codex", "--no-comment"])
        .output()
        .unwrap();
    assert!(
        r.f.assert(out, 4)
            .contains("codex is not on PATH; use --runtime claude")
    );
}

fn sweep_claude(r: &Repo) {
    let out = r
        .command()
        .current_dir(r.path.join("lib"))
        .args([
            "--runtime",
            "claude",
            "--no-comment",
            "--record",
            "../../record",
        ])
        .output()
        .unwrap();
    r.f.assert(out, 0);
}

pub(super) fn without_trailer(r: &Repo) {
    let mut cmd = r.command();
    cmd.env("ORCH_REVIEW_ATTRIBUTION_TRAILER", "0")
        .arg("--record")
        .arg(r.record());
    r.f.assert(cmd.output().unwrap(), 0);
    let root = r.f.root.path();
    fs::remove_file(root.join("validator-prompt")).unwrap();
    let post: Value = serde_json::from_slice(&fs::read(root.join("post")).unwrap()).unwrap();
    let posted = post["body"].as_str().unwrap();
    assert!(posted.ends_with("\n-->\n") && !posted.contains("Generated using"));
}
