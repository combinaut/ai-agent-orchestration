use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use evidence::{Evidence, MARKER};
use flate2::{Compression, write::ZlibEncoder};
use serde_json::json;
use std::io::Write;
const RAW: &str = include_str!("../../../../tests/fixtures/sweep-check/record.json");
#[test]
fn approval_requires_an_independent_session_and_exact_verdict() {
    let record = json!({"head":"a","kind":"codex","session":"other","event":"COMMENTED"});
    let mut review =
        json!({"commit":{"oid":"a"},"body":"Verdict: APPROVE\r\nbody","state":"COMMENTED"});
    assert!(approved(&review, &record, &[], "a"));
    assert!(!approved(
        &review,
        &record,
        &[identity(&record, "a").unwrap()],
        "a"
    ));
    review["body"] = json!("Verdict: APPROVED");
    assert!(!approved(&review, &record, &[], "a"));
}
#[test]
fn dispute_must_be_visible_and_scoped() {
    let data: Value = serde_json::from_str(RAW).unwrap();
    let proof = Evidence {
        id: 7,
        data,
        aliases: vec![],
    };
    for body in [
        "<!-- Sweep dispute 7/F: false -->",
        "> quote\nSweep dispute 7/F: wrong",
        "~~~\nSweep dispute 7/F: wrong\n~~~",
        "Sweep dispute 8/F: wrong",
        "Sweep dispute 7/F: [](/hidden)",
    ] {
        assert!(proof.fixes(body).is_err(), "{body}");
    }
    assert!(proof.fixes("- Sweep dispute 7/F: already handled").is_ok());
}
#[test]
fn compressed_record_requires_complete_stream() {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(RAW.as_bytes()).unwrap();
    let mut bytes = encoder.finish().unwrap();
    let read = |b: &[u8]| {
        evidence::comment(&format!(
            "{MARKER}\n<!-- orch-sweep-record-z\n{}\n-->",
            STANDARD.encode(b)
        ))
    };
    assert!(read(&bytes).is_some());
    assert!(read(&bytes[..bytes.len() - 1]).is_none());
    bytes.push(0);
    assert!(read(&bytes).is_none());
}
#[test]
fn publisher_and_base_are_pinned() {
    let actor = json!({"login":"alice"});
    let text = format!("{MARKER}\n<!-- orch-sweep-record\n{RAW}\n-->");
    let read = |own: &str| {
        Evidence::latest(
            [(5, &actor, text.as_str())].into_iter(),
            "https://github.com/acme/app/pull/1",
            &"a".repeat(40),
            "alice",
            own,
            "bob",
            "",
        )
    };
    assert!(read("bob").is_err());
    assert!(read("alice").unwrap().base("main", "wrong").is_err());
}

fn worker(kind: &str, pane: &str, session: &Value) -> Result<Identity> {
    Identity::worker(
        "p",
        &json!({"agent":kind,"pane_id":pane,"agent_session":session}),
    )
}
#[test]
fn pane_bound_workers_require_valid_sessions() {
    let path = json!({"kind":"path","value":"/private/session"});
    let pi = worker("pi", "p", &path).unwrap();
    assert!(pi.session.starts_with("pi-session-"));
    assert!(
        worker("pi", "q", &path)
            .unwrap_err()
            .to_string()
            .contains("different pi pane")
    );
    assert!(worker("pi", "p", &json!({"kind":"id","value":"/x"})).is_err());
    assert!(worker("pi", "p", &json!({"kind":"path","value":"relative"})).is_err());
    let agy = worker("agy", "p", &Value::Null).unwrap();
    assert!(agy.session.starts_with("agy-pane-"));
    assert!(worker("agy", "q", &Value::Null).is_err());
    assert!(worker("agy", "p", &path).is_err());
}
#[test]
fn independent_sessions_use_matching_identity_types() {
    let agy = worker("agy", "p", &Value::Null).unwrap();
    let named = worker("agy", "p", &json!({"value":"abc"})).unwrap();
    assert!(!agy.independent(&named));
    assert!(!named.independent(&agy));
    let codex = worker("codex", "q", &json!({"value":"abc"})).unwrap();
    assert!(!codex.independent(&named));
    assert!(codex.independent(&agy));
    assert!(agy.independent(&codex));
    assert!(worker("other", "p", &json!({"value":"abc"})).is_err());
    assert!(
        worker("codex", "p", &Value::Null)
            .unwrap_err()
            .to_string()
            .contains("invalid worker session id")
    );
    assert!(identity(&json!({"kind":"codex","session":"","head":"a"}), "a").is_none());
}

#[test]
fn approvals_match_live_head_and_recorded_event() {
    let record = json!({"head":"a","kind":"codex","session":"other","event":"APPROVED"});
    let mut review = json!({"commit":{"oid":"a"},"state":"APPROVED"});
    assert!(approved(&review, &record, &[], "a"));
    assert!(!approved(&review, &record, &[], "b"));
    review["commit"]["oid"] = json!("b");
    assert!(!approved(&review, &record, &[], "a"));
    assert!(!approved(&review, &record, &[], "b"));
    review["commit"]["oid"] = json!("a");
    review["state"] = json!("COMMENTED");
    review["body"] = json!("Verdict: APPROVE");
    assert!(!approved(&review, &record, &[], "a"));
}

#[test]
fn pr_identifiers_and_gate_output() {
    assert_eq!(
        Pr::parse("https://github.com/Ac-Me/r.x_0/pull/52").unwrap(),
        Pr {
            repo: "ac-me/r.x_0".into(),
            number: 52
        }
    );
    for path in [
        "./r/pull/1",
        "a/../pull/1",
        "a//pull/1",
        "/r/pull/1",
        "a/r/issues/1",
        "a/r/pull/",
        "a/r/pull/7/",
        "a/r/pull/x",
        "a/b!/pull/1",
    ] {
        assert!(Pr::parse(&format!("https://github.com/{path}")).is_err());
    }
    assert_eq!(
        lines([Some("a\nb".into()), None, None], "x", true),
        "FAIL independent review - a b\nPASS finalize sweep - verified on x\nPASS pr-defend - recorded on x"
    );
}

#[test]
fn codex_payload_binds_head_and_signs_each_comment() {
    use post::{TRAILER, payload, sign};
    assert!(payload(&json!({"body":"ok","event":"APPROVE"}), "h", "COMMENT").is_none());
    let mut data = payload(
        &json!({"body":"ok","comments":[{"body":"inline"}]}),
        "h",
        "COMMENT",
    )
    .unwrap();
    sign(&mut data, "codex");
    assert_eq!(
        data,
        json!({"body":format!("ok\n\nSent by Codex\n\n{TRAILER}"),"comments":[{"body":format!("inline\n\n{TRAILER}")}],"commit_id":"h","event":"COMMENT"})
    );
    assert!(post::fallback(
        "gh: Cannot approve your own pull request (HTTP 422)",
        b""
    ));
}

#[test]
fn provider_signatures_leave_inline_text_intact() {
    for (kind, name) in [("claude", "Claude"), ("agy", "Gemini")] {
        let mut data = json!({"body":"ok","comments":[{"body":"inline"}]});
        post::sign(&mut data, kind);
        assert_eq!(data["body"], format!("ok\n\nSent by {name}"));
        assert_eq!(data["comments"][0]["body"], "inline");
    }
}
