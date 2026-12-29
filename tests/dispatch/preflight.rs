use super::*;
#[test]
fn validation() {
    for worker in ["", "<codex-worker-model>"] {
        let f = Case::new();
        let text = run(f.dispatch().env("ORCH_CODEX_WORKER_MODEL", worker), false);
        assert!(text.contains("models.codex_worker"), "{text}");
        assert!(!f.read("log").contains("mux "));
    }
    let f = Case::new();
    let out = run(
        f.dispatch()
            .env("ORCH_REVIEW_EXTRA_STEPS", "x".repeat(16385)),
        false,
    );
    assert_eq!(out.trim_end(), "EXTRA STEPS TOO LONG");
    assert!(!f.path(".cache/review-prs/dispatched.json").exists());
    assert!(!f.read("log").contains("mux "));
    let out = run(f.dispatch().env("ORCH_PROVIDERS", "claude"), false);
    assert!(out.contains("codex is off"));
    let out = run(
        f.cmd()
            .args(["dispatch-queue", "--all"])
            .env("ORCH_PROVIDERS", "claude"),
        true,
    );
    assert!(out.contains("codex is off") && !f.path("prompt").exists());
}
#[test]
fn failed_snapshot() {
    for retry in [false, true] {
        let f = Case::new();
        if retry {
            f.put(
                ".cache/review-prs/dispatched.json",
                &json!({URL:{"heads":{HEAD:{"state":"retry"}}}}).to_string(),
            );
        }
        let text = run(f.dispatch().env("SNAPSHOT", "1"), false);
        assert!(
            text.contains("SNAPSHOT FAILED") && text.contains("RELEASED"),
            "{text}"
        );
        assert_eq!(f.state(), if retry { json!("retry") } else { Value::Null });
        assert!(!f.path("prompt").exists());
    }
}
#[test]
fn sweep_failure() {
    for code in ["1", "3", "6", "75", "offline"] {
        let f = Case::new();
        let mut cmd = f.dispatch();
        if code == "offline" {
            cmd.env("OFFLINE", "1");
        } else {
            cmd.env("SWEEP_EXIT", code);
        }
        let out = run(&mut cmd, false);
        assert!(
            out.contains("REMOVED") && !f.path("prompt").exists(),
            "{out}"
        );
        assert_eq!(f.read("log").contains("heavy-slot"), code != "offline");
        assert_eq!(
            f.state(),
            if matches!(code, "1" | "3") {
                json!("blocked")
            } else {
                Value::Null
            },
            "{out}"
        );
    }
}
#[test]
fn late_settings_error() {
    let f = Case::new();
    let out = run(f.dispatch().env("BREAK_CONFIG", "1"), false);
    assert!(
        out.contains("GATE UNAVAILABLE") && out.contains("REMOVED") && out.contains("RELEASED"),
        "{out}"
    );
    assert_eq!(f.state(), Value::Null);
    let f = Case::new();
    let out = run(f.dispatch().env("BREAK_AFTER_PREFLIGHT", "1"), false);
    assert!(
        out.contains("OK open_fix=2")
            && out.contains("invalid TOML")
            && out.contains("REMOVED")
            && out.contains("RELEASED")
            && !f.path("prompt").exists(),
        "{out}"
    );
    assert_eq!(f.state(), Value::Null);
}
#[test]
fn required_retake() {
    let f = Case::new();
    f.put(
        ".cache/review-prs/dispatched.json",
        &json!({URL:{"heads":{HEAD:{"state":"done"}}}}).to_string(),
    );
    let out = run(
        f.kind("re-request")
            .env("STATE", "CHANGES_REQUESTED")
            .env("ORCH_REVIEW_FINALIZE_COMMANDS", ""),
        true,
    );
    let log = f.read("log");
    assert_eq!(f.state(), "done", "{out} {log}");
    assert!(log.contains("worktrees/rev1 owner take review-rev1-sweep --note orch sweep --"));
    assert!(log.contains(&format!(
        "sweep run --pr {URL} --head {HEAD} --base-ref origin/main"
    )));
    assert!(log.find("heavy-slot").unwrap() < log.find("codex queue").unwrap());
    let prompt = f.read("prompt");
    assert!(
        prompt.contains("--sweep-record ")
            && prompt.contains("unchanged head")
            && prompt.contains("Sweep dispute 9/")
            && prompt.contains("open fixes: 2")
    );
}
#[test]
fn disabled() {
    let f = Case::new();
    f.put("policy", "[review]\nfinalize_commands=[]");
    let text = run(f.dispatch().env("OUTAGE", "1"), true);
    assert_eq!(f.state(), "done", "{text}");
    assert!(f.read("prompt").contains("Sweep checks are disabled"));
    assert!(!f.read("log").contains("heavy-slot"));
}
