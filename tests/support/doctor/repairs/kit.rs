use super::*;

#[test]
fn doctor_repairs_links_and_merged_hooks() {
    let temp = home();
    let root = temp.path();
    prepare(root);
    let link = root.join(".local/bin/orch-signal");
    let settings = root.join(".claude/settings.json");
    fs::remove_file(&link).unwrap();
    fs::write(&settings, r#"{"personal":true}"#).unwrap();
    batch(root, br#"[["setup","links"],["setup","hooks"]]"#);
    assert!(link.is_symlink());
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert_eq!(doc["personal"], true);
    assert!(doc["hooks"]["PreToolUse"].is_array());
}
