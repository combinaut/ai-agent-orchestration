use orch::todo::{Answer, Reminder, Snapshot, Submission, choices, digit_answer, remind_until};
use serde_json::json;

#[test]
fn digits_use_last_label_in_first_options_section() {
    let question = include_str!("../fixtures/todo/question.md");
    assert_eq!(
        digit_answer(question, '2').as_deref(),
        Some("2 \"Not \"yet\"\"\n")
    );
    assert_eq!(digit_answer(question, '3'), None);
    assert_eq!(digit_answer("plain", '3').as_deref(), Some("3\n"));
    assert_eq!(
        digit_answer("## Options\n1. \x1b\tA\u{85}  B", '1').as_deref(),
        Some("1 \"A B\"\n")
    );
    assert_eq!(
        digit_answer("## Options\n1. ", '1').as_deref(),
        Some("1 \"\"\n")
    );
}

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
fn panel_requires_exact_label_and_generation() {
    let data: Submission =
        serde_json::from_str(include_str!("../fixtures/todo/answers.json")).unwrap();
    let manifest = serde_json::from_value(
        json!({"k":{"owner":"Kit","text":"Ship? [1: Yes]","generation":100}}),
    )
    .unwrap();
    let seen = serde_json::from_value(json!({"Kit.md\0Ship? [1: Yes]":100})).unwrap();
    assert_eq!(
        data.check(&manifest, &seen).collect::<Vec<_>>(),
        [
            Answer::Ready("one", "k", "Yes"),
            Answer::Failed("two", "answer is not one of the choices"),
            Answer::Failed("three", "unknown item")
        ]
    );
    let changed = serde_json::from_value(json!({"Kit.md\0Ship? [1: Yes]":101})).unwrap();
    assert_eq!(
        data.check(&manifest, &changed).next(),
        Some(Answer::Failed(
            "one",
            "stale answer: item changed; refresh and answer again"
        ))
    );
    let fractional = serde_json::from_value(
        json!({"k":{"owner":"Kit","text":"Ship? [1: Yes]","generation":100.5}}),
    )
    .unwrap();
    assert_eq!(
        data.check(&fractional, &seen).next(),
        Some(Answer::Failed("one", "unknown item"))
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
fn reopen_budget_and_file_identity() {
    let file = Snapshot {
        device: 1,
        inode: 2,
        text: "100.0\n",
    };
    assert_eq!(file.due(true, 100., 19.99), Reminder::Open);
    assert_eq!(file.due(true, 100., 20.), Reminder::Keep);
    assert_eq!(file.due(true, 99., 0.), Reminder::Keep);
    assert_eq!(file.due(false, 99., 0.), Reminder::Remove);
    assert_eq!(file.opened(Some(&file), Some(73)), Reminder::Remove);
    assert_eq!(file.opened(Some(&file), None), Reminder::Retry);
    let replaced = Snapshot { inode: 3, ..file };
    assert_eq!(file.opened(Some(&replaced), Some(0)), Reminder::Keep);
    let changed = Snapshot {
        text: "bad",
        ..file
    };
    assert_eq!(file.opened(Some(&changed), Some(0)), Reminder::Keep);
    assert_eq!(changed.due(true, 100., 0.), Reminder::Remove);
}

#[test]
fn markdown_age_and_targets() {
    use orch::todo::waits;
    let rows = waits(include_str!("../fixtures/todo/output.md")).collect::<Vec<_>>();
    assert_eq!(rows[0].owner, "Kit");
    assert_eq!(rows[0].target(), Some("Architect::Kit"));
    assert_eq!(
        rows[1].link().as_deref(),
        Some("https://github.com/example/kit/pull/7")
    );
    assert_eq!(
        waits("## Kit.md\n- Review [1d]").next().unwrap().text,
        "Review"
    );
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
