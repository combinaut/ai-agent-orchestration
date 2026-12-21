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
    let proof = Evidence { id: 7, data };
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
        )
    };
    assert!(read("bob").is_err());
    assert!(read("alice").unwrap().base("main", "wrong").is_err());
}
