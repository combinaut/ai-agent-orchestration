use super::*;

use crate::domain::todo::item::test_row as row;

fn empty_inputs<'a>(
    open_rows: &'a [Row],
    stuck: &'a [StuckInput],
    empty: &'a HashSet<String>,
    format: &'a NameFormat,
) -> TodoInputs<'a> {
    TodoInputs {
        open_rows,
        due_ids: empty,
        snoozed: 0,
        queued_item_ids: empty,
        stuck,
        format: Some(format),
        now_utc: 1000,
    }
}

#[test]
fn clean_text_marks_controls_bidi_including_alm_and_caps_length() {
    let raw = "Hi\x1b[31m\r\n\u{061C}\u{202E}there";
    let out = clean_text(raw, 64);
    assert!(!out.contains(['\x1b', '\r', '\n', '\u{061C}', '\u{202E}']));
    assert!(out.contains('\u{FFFD}'));
    assert_eq!(clean_text(&"a".repeat(20), 5), "aaaa…");
}

#[test]
fn safe_name_preserves_ordinary_labels_and_replaces_blanks() {
    assert_eq!(safe_name("   ", "Agent", 64), "Agent");
    for label in ["fix/reader", "PR::fix(ui): iOS/iPad tabs"] {
        assert_eq!(safe_name(label, "Agent", 64), label);
    }
    assert_eq!(safe_name("Harbor", "Agent", 64), "Harbor");
}

fn sample_wait_rows() -> Vec<Row> {
    let queued = "Merge -> https://github.com/example/shop/pull/215";
    vec![
        row(
            "harbor.md",
            "Harbor",
            "Merge PR 214 -> https://github.com/example/shop/pull/214",
            "[14m] Merge PR 214 -> https://github.com/example/shop/pull/214",
        ),
        row(
            "lantern.md",
            "Lantern",
            "Pick day? [1: First free] [2: Today] -> Architect::Lantern",
            "[28m] Pick day? [1: First free] [2: Today] -> Architect::Lantern",
        ),
        row(
            "meadow.md",
            "Meadow",
            "Click -> javascript:alert(1)",
            "[5m] Click -> javascript:alert(1)",
        ),
        row("dock.md", "Dock", queued, queued),
    ]
}

#[test]
fn classifies_merges_questions_choices_and_rejects_unsafe_links() {
    let rows = sample_wait_rows();
    let fmt = NameFormat::default();
    let (due, queued) = (
        HashSet::from([rows[1].id.clone()]),
        HashSet::from([wait_key(&rows[3])]),
    );
    let snap = project(&TodoInputs {
        open_rows: &rows,
        due_ids: &due,
        snoozed: 2,
        queued_item_ids: &queued,
        stuck: &[],
        format: Some(&fmt),
        now_utc: 1_767_180_000,
    });
    assert_eq!(snap.status, TodoStatus::Live);
    assert_eq!(
        (snap.merges.len(), snap.questions.len(), snap.snoozed),
        (1, 3, 2)
    );
    assert_eq!(
        snap.merges[0].kind,
        TodoKind::Merge {
            pr_url: "https://github.com/example/shop/pull/214".into(),
            pr_label: "example/shop#214".into(),
        }
    );
    assert!(snap.questions[0].reminder_due);
    assert_eq!(snap.questions[0].title, "Pick day?");
    assert_question(&snap.questions[0], &["First free", "Today"], false);
    assert_question(&snap.questions[1], &[], false);
    assert_question(&snap.questions[2], &[], true);
}

fn assert_question(item: &TodoItem, expected: &[&str], queued: bool) {
    let choices = expected.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(
        item.kind,
        TodoKind::Question {
            choices,
            in_pane: false,
            queued,
        }
    );
}

#[test]
fn ids_stay_stable_when_earlier_item_is_removed() {
    let first = row("a.md", "Harbor", "First", "[1m] First");
    let second = row("b.md", "Lantern", "Second", "[2m] Second");
    let (fmt, empty) = (NameFormat::default(), HashSet::new());
    let both = project(&empty_inputs(&[first, second.clone()], &[], &empty, &fmt));
    let after = project(&empty_inputs(&[second], &[], &empty, &fmt));
    assert_eq!(both.questions[1].id, after.questions[0].id);
    assert_ne!(both.questions[0].id, both.questions[1].id);
}

#[test]
fn caps_items_at_max_and_tracks_stale_transition() {
    let rows: Vec<Row> = (0..80)
        .map(|i| {
            row(
                "a.md",
                "Harbor",
                &format!("Item {i}"),
                &format!("[1m] Item {i}"),
            )
        })
        .collect();
    let (fmt, empty) = (NameFormat::default(), HashSet::new());
    let snap = project(&empty_inputs(&rows, &[], &empty, &fmt));
    assert_eq!(snap.shown_count(), MAX_TODO_ITEMS);
    assert_eq!(snap.omitted, 16);
    assert_eq!(snap.total_count(), 80);

    let mixed = project(&empty_inputs(
        &rows[..MAX_TODO_ITEMS - 1],
        &stuck_inputs(),
        &empty,
        &fmt,
    ));
    assert_eq!((mixed.stuck.len(), mixed.omitted), (1, 3));
    let stale = mark_stale(&snap, 1200);
    assert_eq!(stale.status, TodoStatus::Stale { last_ok_utc: 1000 });
    assert!(!snap.same_view(&stale));
}

fn stuck_inputs() -> [StuckInput; 4] {
    [
        ("k1", "/Users/owner/work", StuckReason::Blocked, None),
        ("k2", "runner", StuckReason::Error, None),
        ("k3", "Harbor", StuckReason::ArchitectIdle, Some(2880)),
        ("k4", "bad-pane", StuckReason::Unreadable, None),
    ]
    .map(|(key, name, reason, minutes)| StuckInput {
        key: key.into(),
        name: name.into(),
        owner: "Harbor".into(),
        reason,
        minutes,
    })
}

#[test]
fn projects_all_stuck_reasons_with_safe_names() {
    let stuck = stuck_inputs();
    let (fmt, empty) = (NameFormat::default(), HashSet::new());
    let snap = project(&empty_inputs(&[], &stuck, &empty, &fmt));
    assert_eq!(snap.stuck.len(), 4);
    assert_eq!(snap.stuck[0].title, "work");
    assert_eq!(snap.stuck[2].age.as_deref(), Some("2d"));
}

#[test]
fn titles_keep_conditions_and_filter_private_words() {
    let rows = [row(
        "x.md",
        "O\u{202e}wner",
        "Ship SYNTH_ENV=demo /Users/demo/project [1: Now ghp_12345678901234567890] [2: Later] after QA",
        "",
    )];
    let (fmt, empty) = (NameFormat::default(), HashSet::new());
    let snap = project(&empty_inputs(&rows, &[], &empty, &fmt));
    let item = &snap.questions[0];
    assert!(item.title.starts_with("Ship SYNTH_ENV=demo project"));
    assert!(item.title.ends_with("after QA"));
    assert!(!item.title.contains("/Users/demo"));
    assert_eq!(item.owner, "O�wner");
    let TodoKind::Question { choices, .. } = &item.kind else {
        panic!()
    };
    assert_eq!(choices[0], "Now [hidden]");
    assert_eq!(choices[1], "Later");
}
