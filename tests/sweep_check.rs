//! Checks sweep evidence in an isolated checkout.
#[path = "sweep_check/checkout.rs"]
mod checkout;
#[path = "sweep_check/conversation.rs"]
mod conversation;

use checkout::{Checkout, refuses, run};
use serde_json::json;
use std::fs;

const BRAIN: &str = "brain/a/.system_generated/logs/transcript_full.jsonl";

#[test]
fn checkout_history() {
    let c = Checkout::new();
    let usage = run(&mut c.checker(), 1);
    assert!(usage.contains("--head") && !usage.contains(r"\n"));
    refuses(&mut c.check(), "no sweep record");
    c.record(&[]);
    assert!(run(&mut c.check(), 0).contains("later"));
    refuses(
        c.check().arg("--exact"),
        "swept commit differs from exact head",
    );
    refuses(
        c.checker().args(["--head", &c.base]),
        "not an ancestor of the PR head",
    );
    refuses(c.check().args(["--base", &c.swept]), "expected");
    refuses(
        c.checker().args(["--head", &"0".repeat(40)]),
        "cannot resolve",
    );
}

#[test]
fn default_store_requires_home() {
    let c = Checkout::new();
    c.record(&["c"]);
    c.claude(".claude/projects/p", "c");
    refuses(
        c.check().env_remove("HOME").env_remove("CLAUDE_CONFIG_DIR"),
        "no supported transcript",
    );
}

#[test]
fn script_uses_only_its_runtime() {
    let c = Checkout::new();
    c.put("projects/p/v.jsonl", &json!({}));
    c.put(
        "sessions/day/rollout-wrong.jsonl",
        &json!({"payload":{"id":"other"}}),
    );
    for family in ["agy", "codex"] {
        let mut script: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/sweep-check/record.json")).unwrap();
        script["head"] = json!(c.swept);
        script["tree"]["head"] = json!(c.swept);
        script["base"] = json!(c.base);
        script["runtime"] = json!(family);
        c.put("record", &script);
        refuses(&mut c.check(), "validator v: no supported transcript");
    }
}

#[test]
fn child_rollouts() {
    let c = Checkout::new();
    let codex = format!("/root/finalize_sweep_validator_{}", &c.swept[..12]);
    c.record(&[&codex]);
    let metadata = |parent: &str, path: &str| json!({"payload":{"source":{"subagent":{"thread_spawn":{"parent_thread_id":parent,"agent_path":path}}}}});
    c.put("sessions/.day/rollout-c.jsonl", &metadata("worker", &codex));
    refuses(&mut c.check(), "no supported transcript");
    for (parent, path) in [("other", codex.as_str()), ("worker", "/other")] {
        c.put("sessions/day/rollout-c.jsonl", &metadata(parent, path));
        refuses(&mut c.check(), "no supported transcript");
    }
    c.put("sessions/day/rollout-c.jsonl", &metadata("worker", &codex));
    run(&mut c.check(), 0);
}

#[test]
fn project_and_session() {
    let c = Checkout::new();
    c.record(&["c"]);
    assert!(run(c.check().arg("--no-transcripts"), 0).contains("attestation only"));
    c.claude("projects/.p", "c");
    refuses(&mut c.check(), "no supported transcript");
    c.claude("projects/p", "c");
    refuses(
        c.checker()
            .args(["--head", &c.head, "--session", "bad/session"]),
        "--session <worker session id> is required",
    );
    run(&mut c.check(), 0);
}

#[test]
fn brain_store() {
    let c = Checkout::new();
    c.record(&["a"]);
    c.put(BRAIN, &json!({"type":"USER_INPUT","content":c.brief()}));
    run(&mut c.check(), 0);
    let path = c.dir.path().join(BRAIN);
    let outside = c.dir.path().join("outside");
    fs::rename(&path, &outside).unwrap();
    std::os::unix::fs::symlink(outside, path).unwrap();
    refuses(&mut c.check(), "no supported transcript");
}
#[path = "sweep_check/parity.rs"]
mod parity;
