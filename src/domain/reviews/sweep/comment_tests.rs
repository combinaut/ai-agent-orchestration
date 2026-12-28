use super::comment::body;
use crate::domain::reviews::gate::{evidence::comment, post::TRAILER};
use serde_json::{Value, json};

fn record() -> Value {
    let mut r: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    r["runtime"] = json!("codex");
    r["verdicts"] = json!({"CONFIRMED_NEW":1,"FALSE":0});
    r
}
#[test]
fn markdown_escapes_cells_and_preserves_the_record() {
    let mut r = record();
    r["items"][0]["file"] = json!("a b/");
    r["items"][0]["summary"] = json!("a|<b&\nc");
    r["items"][0]["dispute"] = json!("3/D");
    r["dropped"] = json!([{"id":"D","file":"root","line":0}]);
    let text = body(&r, true).unwrap();
    assert!(text.contains("disputed <code>3&#47;D</code>"));
    assert!(text.contains("<code>a b&#47;&#58;1</code>"));
    assert!(text.contains("a\\|&lt;b&amp; c"));
    assert!(text.contains("Dropped (1)"));
    assert!(text.contains("<code>root</code>"));
    assert!(text.contains("Raw findings 1, kept 1, open fix 1. Verdicts: CONFIRMED_NEW 1"));
    assert!(!text.contains("FALSE 0"));
    assert!(text.trim_end().ends_with(TRAILER));
    assert_eq!(comment(&text).unwrap(), r);
}
#[test]
fn false_attribution_trailer_drops_trailer_and_blank_line() {
    let r = record();
    let plain = body(&r, false).unwrap();
    assert!(plain.ends_with("\n-->\n"), "{plain}");
    assert!(!plain.contains("Generated using"));
    assert_eq!(comment(&plain).unwrap(), r);
}
#[test]
fn empty_sweep_omits_tables() {
    let mut r = record();
    r["findings"] = json!(0);
    assert!(body(&r, true).unwrap().contains("No findings."));
}

#[test]
fn comments_compress_then_omit_tables_at_the_character_limit() {
    let mut r = record();
    let size = body(&r, true).unwrap().chars().count();
    r["pad"] = json!("");
    let extra = body(&r, true).unwrap().chars().count() - size;
    r["pad"] = json!("x".repeat(65536 - size - extra));
    assert_eq!(body(&r, true).unwrap().chars().count(), 65536);
    r["dropped"] = json!([{"summary":"x".repeat(65536)}]);
    let text = body(&r, true).unwrap();
    assert!(text.contains("limit: Dropped;"));
    assert_eq!(comment(&text).unwrap(), r);
    r["items"][0]["summary"] = json!("x".repeat(65536));
    assert!(body(&r, true).unwrap().contains("limit: Kept, Dropped;"));
}
