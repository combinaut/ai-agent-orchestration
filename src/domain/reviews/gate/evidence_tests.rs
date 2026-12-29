use super::{
    disputes,
    evidence::{Evidence, MARKER, comment},
};
use serde_json::{Value, json};
const URL: &str = "https://github.com/acme/app/pull/1";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
fn record() -> Value {
    serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap()
}
fn latest(data: &Value, login: &str, own: &str) -> Result<Evidence, String> {
    let text = format!("{MARKER}\n<!-- orch-sweep-record\n{data}\n-->");
    let actor = json!({"login":login});
    Evidence::latest(
        [(1, &actor, text.as_str()), (2, &actor, text.as_str())].into_iter(),
        URL,
        HEAD,
        "author",
        own,
        "reviewer",
        "",
    )
}
#[test]
fn only_full_records_for_this_head_and_pr_are_accepted() {
    let data = record();
    let proof = latest(&data, "Author", "author").unwrap();
    assert_eq!(proof.id, 2);
    proof.base("main", &"b".repeat(40)).unwrap();
    assert!(latest(&data, "reviewer", "author").is_ok());
    assert!(latest(&data, "reviewer", "").is_ok());
    assert!(latest(&data, "outsider", "author").is_err());
    assert!(latest(&data, "owner", "owner").is_ok());
    assert!(latest(&data, "author", "owner").is_err());
    for (key, value) in [
        ("head", "x"),
        ("pr", "https://github.com/acme/app/pull/2"),
        ("kind", "partial"),
        ("tool", "other"),
    ] {
        let mut invalid = record();
        invalid[key] = json!(value);
        assert!(
            latest(&invalid, "author", "author")
                .err()
                .unwrap()
                .contains("no full")
        );
    }
    assert!(comment(&format!("<!-- orch-sweep-record\n{data}\n-->")).is_none());
}

#[test]
fn only_undisputed_fixes_block_approval() {
    let mut proof = Evidence {
        id: 8,
        aliases: vec![],
        data: record(),
    };
    assert!(proof.fixes("").unwrap_err().ends_with("undisputed: 8/F"));
    proof.data["items"][0]["class"] = json!("nit");
    proof.fixes("").unwrap();
    proof.data["items"][0]["class"] = json!("fix");
    proof.data["items"][0]["dispute"] = json!("7/F");
    proof.fixes("").unwrap();
}

#[test]
fn quote_and_fence_boundaries_control_dispute_visibility() {
    let line = "Sweep dispute 8/F: valid";
    for prefix in [
        "> quote\n\n",
        "> quote\n# Title\n",
        "> quote\n- ",
        "> quote\n~~~\n~~~\n",
        "~~\n",
        "~~~\n> quote\n~~~\n",
    ] {
        assert!(
            disputes::parse(&format!("{prefix}{line}")).contains(&(8, "F".into())),
            "{prefix:?}"
        );
    }
    for prefix in [
        "> quote\n#word\n",
        "> quote\n####### title\n",
        "> quote\n~~\n",
        "~~~\n~~~ text\n",
        "~~~~\n~~~\n",
        "~~~\n```\n",
    ] {
        assert!(
            disputes::parse(&format!("{prefix}{line}")).is_empty(),
            "{prefix:?}"
        );
    }
}

#[test]
fn evidence_has_at_most_fifty_slices() {
    for n in [26, 50, 51] {
        let mut data = record();
        data["slices"] = json!(n);
        data["plan"] = Value::Array(
            (0..n)
                .map(|i| json!({"lines":1,"files":[{"path":i.to_string(),"lines":1}]}))
                .collect(),
        );
        data["sweep_agents"] = json!(2 * n + 1);
        data["sweep_agent_ids"] =
            Value::Array((0..=2 * n).map(|i| json!(format!("job{i}"))).collect());
        assert_eq!(latest(&data, "author", "author").is_ok(), n <= 50);
    }
}

#[test]
fn decompressed_record_limit_includes_four_mib() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;
    let mut text = json!({"tool":"orch-sweep"}).to_string();
    text.push_str(&" ".repeat(4 * 1024 * 1024 - text.len()));
    for allowed in [true, false] {
        let mut z = ZlibEncoder::new(vec![], Compression::fast());
        z.write_all(text.as_bytes()).unwrap();
        let encoded = STANDARD.encode(z.finish().unwrap());
        assert_eq!(
            comment(&format!(
                "{MARKER}\n<!-- orch-sweep-record-z\n{encoded}\n-->"
            ))
            .is_some(),
            allowed
        );
        text.push(' ');
    }
}

#[test]
fn record_id_ignores_key_order_and_escapes() {
    use sha2::{Digest, Sha256};
    let a: Value = serde_json::from_str(r#"{"z":"café","a":{"y":1,"x":2}}"#).unwrap();
    let b: Value = serde_json::from_str(r#"{"a":{"x":2,"y":1},"z":"caf\u00e9"}"#).unwrap();
    assert_eq!(
        super::evidence::record_id(&a),
        super::evidence::record_id(&b)
    );
    assert_eq!(
        super::evidence::record_id(&a),
        hex::encode(Sha256::digest(r#"{"a":{"x":2,"y":1},"z":"café"}"#))
    );
}

#[test]
fn fenced_opener_keeps_later_citation() {
    let id = "a".repeat(64);
    let body = format!("~~~\n<!--\n~~~\n\nSweep record: {id}");
    assert_eq!(disputes::citation(&body).unwrap(), Some(id));
}

#[test]
fn indented_examples_are_not_citations() {
    let id = "a".repeat(64);
    for prefix in ["    ", "\t"] {
        let body = format!("{prefix}Sweep record: {id}");
        assert_eq!(disputes::citation(&body).unwrap(), None);
    }
}
