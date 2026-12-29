use super::*;
use serde_json::json;

fn worker(kind: &str, pane: &str, value: &str) -> Identity {
    Identity::worker(
        pane,
        &json!({"agent":kind,"pane_id":pane,"agent_session":{"kind":"path","value":value}}),
    )
    .unwrap()
}

#[test]
fn approval_compares_sessions_across_panes() {
    for (kind, first, second) in [
        ("pi", "/sessions/author.jsonl", "/sessions/other.jsonl"),
        ("agy", "conversation", "other"),
        ("cursor", "author", "reviewer"),
    ] {
        let author = worker(kind, "pane1", first);
        let resumed = worker(kind, "pane2", first);
        let independent = worker(kind, "pane2", second);
        let review = json!({"commit":{"oid":"head"},"state":"APPROVED"});
        let accepts = |id: &Identity| {
            approved(
                &review,
                &json!({"kind":kind,"session":id.session,"head":"head","event":"APPROVED"}),
                std::slice::from_ref(&author),
                "head",
            )
        };
        assert!(!accepts(&resumed));
        assert!(accepts(&independent));
    }
    let path = "/sessions/author.jsonl";
    assert_eq!(
        worker("pi", "p", path).session,
        format!("pi-session-{}", hex::encode(Sha256::digest(path)))
    );
}
#[test]
fn invalid_session_is_never_recordable() {
    for data in [
        json!({"agent":"pi","pane_id":"p","agent_session":{"kind":"path","value":""}}),
        json!({"agent":"pi","agent_session":{"kind":"path","value":"/path"}}),
        json!({"agent":"cursor","pane_id":"p"}),
    ] {
        assert!(Identity::worker("p", &data).is_err());
    }
}

#[test]
fn dispute_reasons_and_pasted_diagnostics() {
    let proof = evidence::Evidence {
        id: 7,
        aliases: vec![],
        data: json!({"items":[{"id":"F","class":"fix"},{"id":"G","class":"fix"},{"id":"H","class":"nit"}]}),
    };
    for reason in ["...", "---", "[]()", "[](https://example.invalid)"] {
        assert!(
            proof
                .fixes(&format!("Sweep dispute 7/F: {reason}"))
                .unwrap_err()
                .ends_with("undisputed: 7/F, 7/G")
        );
    }
    for reason in ["handled at line 7", "7", "é"] {
        let text = format!("Sweep dispute 7/F: {reason}");
        let error = proof.fixes(&text).unwrap_err();
        assert!(error.ends_with("undisputed: 7/G"));
        proof
            .fixes(&format!(
                "ERROR: {error}\n{text}\nSweep dispute 7/G: corrected"
            ))
            .unwrap();
    }
}
