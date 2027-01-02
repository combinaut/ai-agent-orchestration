use super::*;

#[test]
fn open_requests_survive_notes_and_numbered_lists() {
    let items = Source::waits("## Waits on the user\n1. (answered 18:30) Done.\n2. Priority this week?\n- merge OK given. Nothing to ask.\n- Go for read-only checks.\n- Ask later: older gap\n- Later one named merge OK per PR.\n- user said Monday: raise again Monday 2027-01-04\n- Backlog or worker.").unwrap();
    assert_eq!(
        items,
        [
            "Priority this week?",
            "Go for read-only checks.",
            "Backlog or worker."
        ]
    );
}

#[test]
fn date_defers_a_question_until_local_midnight() {
    use crate::domain::todo::{Hidden, Visibility, Wait};
    let text = "Ask: Which day? | Why: We need a date. [1: Today] [2: Tomorrow] [pick: 2] [not before: 2027-01-04] -> Architect::Travel";
    let wait = Wait {
        owner: "Travel",
        text,
    };
    let mut hidden = Hidden::default();
    let start = "2027-01-04"
        .parse::<jiff::civil::Date>()
        .unwrap()
        .at(0, 0, 0, 0)
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
        .as_duration()
        .as_secs_f64();
    assert!(matches!(
        hidden.visibility(wait, start - 1.),
        Visibility::Later(_)
    ));
    assert_eq!(hidden.visibility(wait, start), Visibility::Open);
    hidden.remind(wait, None);
    assert_eq!(hidden.visibility(wait, start - 1.), Visibility::Open);
}

#[test]
fn legacy_requests_include_unnumbered_questions() {
    let text = "## Waits on the user\nPlease approve the change?\n- PR 12 merged.\n- CI is green.\n- Please approve PR 3\n- merge OK given. Should I deploy?\n- Choose [1: Now] -> Architect::Travel";
    assert_eq!(
        Source::waits(text).unwrap(),
        [
            "Please approve the change?",
            "Please approve PR 3",
            "merge OK given. Should I deploy?",
            "Choose [1: Now] -> Architect::Travel"
        ]
    );
}

#[test]
fn merge_question_tracks_pr_even_with_choices() {
    let text = "Merge: Merge infra 890? | Why: This fixes the report. [1: Yes] [2: Not now] [pick: 1] -> https://github.com/combinaut/infra/pull/890";
    assert_eq!(
        crate::domain::todo::target::link(text).as_deref(),
        Some("https://github.com/combinaut/infra/pull/890")
    );
}

#[test]
fn chat_hold_needs_owner_confirmation() {
    let state: crate::domain::todo::State = serde_json::from_value(serde_json::json!({
        "first_seen":{"Travel.md\u{0}Which day?":1},
        "review":{"holds":{"Travel.md\u{0}Which day?":2}}
    }))
    .unwrap();
    let rows = state.rows("## Travel.md\n- Which day?\n");
    assert!(!rows[0].answerable());
}
