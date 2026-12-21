use super::*;
#[test]
fn ordered_matches_and_bounds() {
    let rules=Rules::parse(r#"[{"kind":"A","paths":["**/*.{rb,js}"],"pattern":"(?i)x","exclude":["test/"]},{"kind":"B","paths":["**"]}]"#,"vendor/").unwrap().unwrap();
    assert!(rules.select("vendor/a.js").empty());
    assert_eq!(rules.select("test/a.js").classify("X"), Some("B"));
    let file = rules.select("a.rb");
    assert_eq!(file.classify("X"), Some("A"));
    assert_eq!(file.classify(&format!("{}X", "é".repeat(2000))), Some("B"));
    assert!(file.kinds(b"x\0").is_empty());
    assert_eq!(file.kinds(b""), BTreeSet::from(["B"]));
    assert_eq!(file.kinds(b"x\nx\nb"), BTreeSet::from(["A", "B"]));
}
#[test]
fn rejects_unbounded_rule_count() {
    let entries = vec![serde_json::json!({"kind":"X","paths":["**"]}); 65];
    assert!(Rules::parse(&Value::Array(entries).to_string(), "").is_err());
}
