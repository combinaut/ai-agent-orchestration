use orch::todo::{choices, remind_until};
use serde_json::json;

#[test]
fn choices_have_one_to_nine_consecutive_ids_and_bounded_labels() {
    assert_eq!(choices("[1: Yes] [2: No] -> [3: Ignore]"), ["Yes", "No"]);
    for invalid in ["[0: No]", "[1: No] [3: Yes]", "[1:   ]", "[01: No]"] {
        assert_eq!(choices(invalid), [] as [&str; 0]);
    }
    let nine = "[1: ok][2: ok][3: ok][4: ok][5: ok][6: ok][7: ok][8: ok][9: ok]";
    assert_eq!(choices(nine).len(), 9);
    assert_eq!(choices(&format!("{nine}[10: ok]")), [] as [&str; 0]);
    assert_eq!(
        choices(&format!("[1: {}]", "界".repeat(513))),
        [] as [&str; 0]
    );
}

#[test]
fn presets_and_typed_durations() {
    for (key, expected) in [
        ("pick1", 1000.),
        ("pick2", 3700.),
        ("pick3", 7300.),
        ("pick4", 14500.),
        ("pick5", 89100.),
        (" 30M ", 1900.),
        ("3h", 10900.),
    ] {
        assert_eq!(remind_until(key, 100., 89100.), Some(expected));
    }
    for invalid in ["0m", "12345h", "3", "3d", "+1m", "界"] {
        assert_eq!(remind_until(invalid, 0., 0.), None);
    }
}

#[test]
fn view_rechecks_snooze_and_preserves_ignored() {
    use orch::todo::{Hidden, Visibility, Wait};
    let item = Wait {
        owner: "Kit",
        text: "Ship?",
    };
    let mut hidden: Hidden = serde_json::from_value(json!({"ignored":["Old\0Wait"]})).unwrap();
    hidden.remind(item, Some(50.));
    assert_eq!(hidden.visibility(item, 50.), Visibility::Due);
    hidden.remind(item, Some(100.));
    assert!(!hidden.expire(item, 51.));
    assert_eq!(hidden.visibility(item, 51.), Visibility::Later(100.));
    assert!(hidden.expire(item, 100.));
    assert_eq!(hidden.visibility(item, 100.), Visibility::Open);
    hidden.dismiss(item);
    assert_eq!(hidden.visibility(item, 100.), Visibility::Dismissed);
    assert_eq!(
        serde_json::to_value(hidden).unwrap(),
        json!({"dismissed":["Kit\0Ship?","Old\0Wait"],"later":{}})
    );
}
