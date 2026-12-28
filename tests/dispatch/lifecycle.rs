use super::*;
#[test]
fn incomplete() {
    for (key, msg) in [
        ("PARTIAL", "VERIFY FAILED"),
        ("BUSY", "INCOMPLETE"),
        ("UNREADABLE", "INCOMPLETE"),
        ("PROMPT_STATUS", "INCOMPLETE"),
        ("FINDING", "UNPOSTED CODE FINDING: x"),
    ] {
        let f = Case::new();
        let mut cmd = f.dispatch();
        cmd.env("NONE", "1")
            .env(key, if key == "FINDING" { msg } else { "1" });
        if key == "UNREADABLE" {
            cmd.env("PROMPT_STATUS", "1");
        }
        let text = run(&mut cmd, true);
        assert!(
            text.contains(msg) && text.contains("LEFT OPEN") && !text.contains("REMOVED"),
            "{text}"
        );
        assert_eq!(f.state(), "pending");
        assert_eq!(f.read("log").matches("gate\n").count(), 1);
    }
}
#[test]
fn rejected_input() {
    for owned in [true, false] {
        let f = Case::new();
        let text = run(
            f.dispatch()
                .env("REJECT", "1")
                .env("PANE", if owned { "" } else { "w9-p2" }),
            true,
        );
        assert_eq!(text.contains("RELEASED"), owned, "{text}");
        assert_eq!(text.contains("CLOSED"), owned);
        assert_eq!(
            f.state(),
            if owned { Value::Null } else { json!("pending") }
        );
    }
}
#[test]
fn hooks() {
    let hook = "1 hook needs review before it can run\nPreToolUse\nSessionStart\nUserPromptSubmit";
    for (screen, caller) in [
        (hook, false),
        ("Update available", false),
        ("3 hooks need review before they can run", true),
    ] {
        let f = Case::new();
        let out = run(
            f.dispatch()
                .env("SCREEN", screen)
                .env("AFTER", hook)
                .env("PANE", if caller { "w9-p2" } else { "" }),
            false,
        );
        assert!(out.contains("HOOKS UNTRUSTED"), "{out}");
        assert_eq!(out.contains("UPDATE BANNER"), screen.starts_with("Update"));
        assert_eq!(out.contains("LEFT OPEN"), caller);
        assert_eq!(
            out.contains("PreToolUse SessionStart UserPromptSubmit"),
            !caller
        );
        assert_eq!(f.state(), "blocked");
        assert!(!f.path("prompt").exists());
        assert_eq!(f.read("log").contains("pane close"), !caller);
    }
}
#[test]
fn caller_pane() {
    let f = Case::new();
    let out = run(
        f.dispatch()
            .env("PANE", "w9-p2")
            .env(
                "SCREEN",
                "Hooks and review are available from the help menu",
            )
            .env("ORCH_CODEX_WORKER_MODEL", "<worker>")
            .env("ORCH_CODEX_SMART_MODEL", "only-smart")
            .env("STATE", "CHANGES_REQUESTED"),
        true,
    );
    assert_eq!(f.state(), "done", "{out}");
    let log = f.read("log");
    assert!(log.contains(r#" = { trust_level = "trusted" } }"#), "{log}");
    assert!(
        log.contains("--model only-smart --cd ")
            && log.contains("/worktrees/rev1 -c project_doc_max_bytes=0")
    );
    assert!(
        !log.contains("pane split")
            && !log.contains("pane close")
            && !log.contains("worktree remove")
    );
    assert!(out.contains("LEFT OPEN"));
}
#[test]
fn approval_outages() {
    for key in ["OUTAGE", "PANE", "PROMPT_STATUS", "CLOSE_FAIL"] {
        let f = Case::new();
        f.proof(false);
        let text = run(
            f.dispatch()
                .env("OUTAGE", "1")
                .env(key, if key == "PANE" { "w9-p2" } else { "1" }),
            key != "CLOSE_FAIL",
        );
        assert!(
            text.contains("LASTREVIEW APPROVED") && text.contains("GATE UNAVAILABLE"),
            "{text}"
        );
        if key == "OUTAGE" {
            assert_eq!(f.state(), "retry");
            assert!(text.contains("REMOVED") && text.contains("RETRYABLE"));
        } else {
            assert_eq!(f.state(), "pending");
            assert!(text.contains("LEFT OPEN") && !text.contains("REMOVED"));
        }
    }
}
#[test]
fn posted_approval_requires_gate() {
    for (state, expected) in [("APPROVED", "blocked"), ("CHANGES_REQUESTED", "done")] {
        let f = Case::new();
        f.proof(true);
        let text = run(f.dispatch().env("STATE", state), true);
        assert_eq!(f.state(), expected, "{text}");
        assert_eq!(text.contains("GATE FAILED"), state == "APPROVED");
        assert!(!f.read("log").contains("heavy-slot"));
        assert!(f.read("prompt").contains("--sweep-record "));
        check_prompt(&f.read("prompt"));
    }
}
fn check_prompt(prompt: &str) {
    for s in [
        &format!("{URL}#issuecomment-42"),
        "Sweep dispute 42/<finding-id>:",
        "optionally indented or prefixed by -, +, *, 1. or 1)",
        "Do not bold/backtick the label",
        "letter or digit",
        "Exit 3 means undisputed open fix findings",
        "post-review checks only the dispute lines in the body of the APPROVE call you send",
        "lines in a REQUEST_CHANGES, COMMENT or earlier review do not count toward it",
        "already fixed at this head (such as a PR-text finding fixed by a later edit) still needs its dispute line",
        "Does this case really happen?",
        "send APPROVE with one dispute line for each of them in that body",
        "nothing was posted",
        "send APPROVE once more",
        "otherwise post REQUEST_CHANGES quoting its ERROR line",
        "When that covers every open fix and nothing else blocks",
        "If you judge every named finding false or already fixed at this head and nothing else blocks",
        "If that second APPROVE also exits 3, post REQUEST_CHANGES quoting its ERROR line",
        "Exit 1 is a process refusal",
    ] {
        assert!(prompt.contains(s), "{s}");
    }
    assert!(!prompt.contains("with exit 1, post REQUEST_CHANGES"));
}

#[test]
fn approval_uses_its_record_after_a_second_sweep() {
    use sha2::{Digest, Sha256};
    let f = Case::new();
    f.proof(false);
    let record: Value =
        serde_json::from_str(include_str!("../fixtures/sweep-check/record.json")).unwrap();
    let id = hex::encode(Sha256::digest(record.to_string()));
    f.put("submitted",&json!([[{"id":2,"state":"COMMENTED","commit_id":HEAD,"user":{"login":"me"},"submitted_at":"1","body":format!("Verdict: APPROVE\n\nSweep record: {id}")}]]).to_string());
    let out = run(&mut f.dispatch(), true);
    assert_eq!(f.state(), "blocked", "{out}");
    assert!(out.contains("missing"), "{out}");
}
