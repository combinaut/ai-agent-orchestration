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
    ] {
        assert_eq!(target::link(body), None);
    }
}

#[test]
fn fallback_order_and_exact_labels() {
    let mut rows = serde_json::json!({"result":{"panes":[
    {"pane_id":"coord","tokens":{"role":"coordinator"}},
    {"pane_id":"other","label":"To-do list"},
    {"pane_id":"tag","tokens":{"todo":""}},
    {"pane_id":"todo","label":"To-do"},
    {"pane_id":"a","title":"Q: first"},
    {"pane_id":"b","terminal_title_stripped":"Q: last"}
    ]}});
    for expected in ["b", "a", "todo", "tag", "coord", "coord"] {
        let panes = question::Panes::parse(&rows);
        assert_eq!(panes.fallback().unwrap(), expected);
        rows["result"]["panes"].as_array_mut().unwrap().pop();
    }
    assert_eq!(
        question::Panes::parse(&rows).fallback().unwrap_err().code(),
        69
    );
}

#[test]
fn hide_can_be_a_question_name() {
    let req = question::Request::parse(&["hide".into(), "hide.md".into()], true).unwrap();
    assert!(matches!(req.action, question::Action::Open(_)));
    for invalid in ["", "BAD", "go--now", "-bad", "bad-", "a.b", "../go"] {
        assert!(question::Request::parse(&["close".into(), invalid.into()], false).is_err());
    }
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
fn last_matching_question_wins() {
    let rows = serde_json::json!({"result":{"panes":[
        {"pane_id":"a","title":"Q: go"},
        {"pane_id":"b","label":"Q: go"},
        {"pane_id":"c","title":"Q: next"}
    ]}});
    assert_eq!(Panes::parse(&rows).named("Q: go"), Some("b"));
}

#[test]
fn crlf_counts_as_one_break_and_terminal_breaks_add_no_line() {
    assert_eq!(
        status::lines("a\r\nb\r\r\nc\n").collect::<Vec<_>>(),
        ["a", "b", "", "c"]
    );
    assert_eq!(status::lines("").count(), 0);
}
