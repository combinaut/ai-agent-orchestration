use super::*;
use crate::domain::remote::todo::{StuckReason, TodoItem, TodoKind, TodoStatus, unavailable};

fn item(id: &str, owner: &str, title: &str, age: Option<&str>, kind: TodoKind) -> TodoItem {
    TodoItem {
        id: id.into(),
        owner: owner.into(),
        title: title.into(),
        age: age.map(str::to_owned),
        reminder_due: false,
        kind,
    }
}

fn sample_question() -> TodoItem {
    let mut question = item(
        "w-2222222222222222",
        "Lantern",
        "Pick day?",
        Some("5m"),
        TodoKind::Question {
            choices: vec!["First free".into(), "Today".into()],
            in_pane: false,
            queued: true,
        },
    );
    question.reminder_due = true;
    question
}

fn sample_snap() -> TodoSnapshot {
    let merge = TodoKind::Merge {
        pr_url: "https://github.com/example/shop/pull/214".into(),
        pr_label: "example/shop#214".into(),
    };
    let stuck = TodoKind::Stuck {
        reason: StuckReason::Waiting,
        minutes: Some(22),
    };
    TodoSnapshot {
        rev: 1,
        captured_utc: 1_767_180_000,
        status: TodoStatus::Live,
        failures: vec![],
        watcher_stale_utc: None,
        merges: vec![item(
            "w-1111111111111111",
            "Harbor",
            "Merge PR 214",
            Some("14m"),
            merge,
        )],
        questions: vec![sample_question()],
        stuck: vec![item(
            "s-3333333333333333",
            "Meadow",
            "dock-tests",
            None,
            stuck,
        )],
        snoozed: 1,
        omitted: 0,
    }
}

#[test]
fn renders_read_only_sections_plain_numbered_choices_and_no_buttons_or_inline_style() {
    let html = fragment(&sample_snap());
    for expected in [
        "3 items need you",
        "Merges to approve",
        "Questions",
        "Stuck agents",
        "https://github.com/example/shop/pull/214",
        "rel=\"noopener noreferrer\"",
        "<ol class=\"choices\">",
        "<li>First free</li>",
        "Answer queued on Mac",
        "1 snoozed on Mac",
    ] {
        assert!(html.contains(expected), "missing {expected}");
    }
    for forbidden in ["<button", "style=", "class=\"pill"] {
        assert!(!html.contains(forbidden), "unexpected {forbidden}");
    }
}

#[test]
fn empty_and_unavailable_use_distinct_words_in_list_and_detail() {
    let empty = TodoSnapshot {
        merges: vec![],
        questions: vec![],
        stuck: vec![],
        snoozed: 0,
        ..sample_snap()
    };
    assert!(fragment(&empty).contains("Nothing needs you right now"));
    assert!(
        detail_html(&empty)
            .into_string()
            .contains("Nothing needs you right now")
    );

    let down = unavailable(1_767_180_000);
    let down_list = fragment(&down);
    let down_detail = detail_html(&down).into_string();
    assert!(down_list.contains("To-do list unavailable"));
    assert!(down_list.contains("Cannot read to-do data"));
    assert!(!down_list.contains("Nothing needs you right now"));
    assert!(down_detail.contains("To-do list unavailable"));
    assert!(!down_detail.contains("Nothing needs you right now"));
}

#[test]
fn caps_fragment_size_within_12_kib_and_escapes_markup() {
    let mut snap = sample_snap();
    snap.questions = (0..64)
        .map(|i| {
            item(
                &format!("w-{i:016x}"),
                "<b>Harbor</b>",
                &format!("<script>x</script> {}", "w".repeat(120)),
                Some("1m"),
                TodoKind::Question {
                    choices: vec!["Choice A".into(), "Choice B".into()],
                    in_pane: false,
                    queued: false,
                },
            )
        })
        .collect();
    let html = fragment(&snap);
    assert!(html.len() <= MAX_TODO_FRAGMENT_BYTES, "len={}", html.len());
    assert!(html.contains("more items not shown"));
    assert!(html.contains("&lt;script&gt;"));
    assert!(!html.contains("<script>") && !html.contains("<b>Harbor</b>"));
}

#[test]
fn all_clear_requires_a_live_zero_total() {
    let mut snap = crate::domain::remote::todo::empty(10);
    snap.omitted = 1;
    for state in [
        snap,
        crate::domain::remote::todo::mark_stale(&crate::domain::remote::todo::empty(10), 20),
    ] {
        assert!(!fragment(&state).contains("Nothing needs"));
        assert!(!detail_html(&state).into_string().contains("Nothing needs"));
    }
}
