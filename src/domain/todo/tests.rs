use super::*;
use std::collections::BTreeMap;

fn saved() -> State {
    serde_json::from_str(include_str!("../../../tests/fixtures/todo/state.json")).unwrap()
}

fn scan(text: Option<&str>) -> Scan {
    let text = text?;
    Some(BTreeMap::from([(
        "Kit.md".to_owned(),
        Source::parse("Kit.md", text),
    )]))
}

#[test]
fn saved_generation_and_ages() {
    let mut state = saved();
    let text = include_str!("../../../tests/fixtures/todo/status.md");
    let expected = include_str!("../../../tests/fixtures/todo/output.md");
    for (time, age) in [
        (99.0, "now"),
        (159.9, "now"),
        (160.0, "1m"),
        (3700.0, "1h"),
        (86500.0, "1d"),
    ] {
        assert_eq!(
            state.merge(scan(Some(text)), std::iter::empty(), time),
            expected.replace("[now]", &format!("[{age}]"))
        );
    }
}

#[test]
fn only_matching_queue_entries_hide_a_wait() {
    for (generation, discarded, visible) in [
        (Some(100), false, false),
        (None, false, false),
        (Some(99), false, true),
        (Some(100), true, true),
    ] {
        let record = serde_json::json!({"item_id":"Kit.md\0Read -> https://github.com/Example/Kit/pull/7","generation":generation,"discarded":discarded});
        let item = serde_json::from_value(record).unwrap();
        assert_eq!(
            saved()
                .merge(None, std::iter::once(item), 120.0)
                .contains("Read"),
            visible
        );
    }
}

#[test]
fn parking_survives_outage_and_deletion_resets_age() {
    let mut state = saved();
    let text = include_str!("../../../tests/fixtures/todo/status.md");
    let text = &format!("{text}\nPaused: parked workspace=x");
    let empty = "Nothing waits on you.\n";
    for sources in [scan(Some("Paused: parked workspace=x")), scan(None)] {
        assert_eq!(state.merge(sources, std::iter::empty(), 300.0), empty);
    }
    assert!(
        state
            .merge(scan(Some(text)), std::iter::empty(), 300.0)
            .contains("[3m]")
    );
    assert_eq!(
        state.merge(scan(Some("")), std::iter::empty(), 301.0),
        empty
    );
    assert!(
        state
            .merge(scan(Some(text)), std::iter::empty(), 302.0)
            .contains("[now]")
    );
}

#[test]
fn only_unambiguous_targets_are_cached() {
    assert_eq!(
        target::link("read -> WWW.Github.COM/O/R/issues/1").as_deref(),
        Some("https://github.com/o/r/issues/1")
    );
    for body in [
        "[1: Yes] -> github.com/o/r/pull/1",
        "github.com/o/r/issues/1",
        "read -> github.com/o/r/issues/1/",
        "read -> github.com/./r/issues/1",
        "read -> github.com/../r/pull/1",
        "read -> github.com/o/./pull/1",
        "read -> github.com/o/../issues/1",
        "read -> github.com/o/r/issues/１",
        "read -> github.com/o/r/issues/1 ",
        "read [１: Yes] -> github.com/o/r/issues/1",
    ] {
        assert_eq!(target::link(body), None);
    }
}

#[test]
fn empty_wait_notes_allow_qualifiers_and_punctuation() {
    for note in [
        "Nothing now.",
        "(NONE yet!)",
        "Nothing open",
        "none right now…",
        "Nothing at the moment.",
        "Nothing from the user!",
    ] {
        let text = format!("## Waits on the user\n- {note}");
        assert_eq!(Source::waits(&text), Some(vec![]), "{note}");
    }
}

#[test]
fn questions_with_empty_note_prefixes_stay_visible() {
    let text = "## Waits on the user\n- Nothing merged yet: may I merge 384?\n- None of the checks ran, rerun?";
    assert_eq!(
        Source::waits(text).unwrap(),
        [
            "Nothing merged yet: may I merge 384?",
            "None of the checks ran, rerun?"
        ]
    );
}

#[test]
fn wait_ids_use_all_line_breaks_and_spaces() {
    for sep in [
        "\n", "\r", "\r\n", "\x0b", "\x0c", "\x1c", "\x1d", "\x1e", "\u{85}", "\u{2028}",
        "\u{2029}",
    ] {
        let text = ["## Waits on the user\x1f", "- first\x1f \tword", "- second"].join(sep);
        let mut state = State::default();
        state.merge(scan(Some(&text)), std::iter::empty(), 1.0);
        let saved = serde_json::to_value(state).unwrap();
        assert_eq!(
            saved["first_seen"],
            serde_json::json!({"Kit.md\0first word":1.0,"Kit.md\0second":1.0})
        );
    }
}

#[test]
fn live_records_hide_waits_and_retained_items_drop_age() {
    for discarded in [serde_json::Value::Null, 0.into(), false.into()] {
        let id = "Kit.md\0Read -> https://github.com/Example/Kit/pull/7";
        let mut raw = serde_json::to_value(saved()).unwrap();
        raw["items"][id]["age"] = "old".into();
        raw["items"][id]["custom"] = 1.into();
        let mut state: State = serde_json::from_value(raw).unwrap();
        let record = serde_json::json!({"item_id":id,"discarded":discarded});
        let pending = serde_json::from_value(record).unwrap();
        assert!(
            !state
                .merge(None, std::iter::once(pending), 123.)
                .contains("Read")
        );
        let item = &serde_json::to_value(state).unwrap()["items"][id];
        assert!(item.get("age").is_none());
        assert_eq!(item["custom"], 1);
    }
}

#[test]
fn crlf_counts_as_one_break_and_terminal_breaks_add_no_line() {
    assert_eq!(
        status::lines("a\r\nb\r\r\nc\n").collect::<Vec<_>>(),
        ["a", "b", "", "c"]
    );
    assert_eq!(status::lines("").count(), 0);
}

#[test]
fn popup_keeps_pane_questions_from_inactive_workspaces() {
    let mut state = State::default();
    state
        .presence
        .inactive_sources
        .insert("workspace-w1.md".into());
    let rows = state
        .rows("## workspace-w1.md\n- Ship?\n- Enter to answer in the pane: Choose? -> Worker\n");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].in_pane());
}
