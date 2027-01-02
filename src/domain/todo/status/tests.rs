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
    let text = "Merge: Merge combinaut/infra 890? | Why: This fixes the report. [1: Yes] [2: Not now] [pick: 1] -> https://github.com/combinaut/infra/pull/890";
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

#[test]
fn compatibility_keeps_implicit_asks() {
    for request in [
        "Per-colour decisions on review page -> Architect::Colours",
        "33278: your review, Author Reviewed label, named merge OK.",
        "Post the Slack text. I do not send Slack.",
        "Yes/no: add a GitHub check",
        "needs the user's OK before any real client.",
        "Option 1 rejected. Option 2 open.",
        "A leave it (my pick), B hide it.",
        "Not asked again yet: \"Read the numbers now?\"",
        "Forward the probe report when it arrives.",
        "Approve the PR (user or another person)",
    ] {
        let raw = format!("## Waits on the user\n- {request}");
        assert_eq!(Source::waits(&raw).unwrap(), [request]);
    }
}

#[test]
fn later_legacy_decisions_are_recoverable() {
    use crate::domain::todo::{Hidden, Visibility, Wait};
    for text in [
        "Not asked again yet: \"Read the numbers now?\"",
        "CI identity (parked, user said not now) [1: New] [2: Existing] -> Team",
    ] {
        let wait = Wait {
            owner: "Team",
            text,
        };
        let mut hidden = Hidden::default();
        assert!(matches!(hidden.visibility(wait, 1.), Visibility::Later(_)));
        hidden.remind(wait, None);
        assert_eq!(hidden.visibility(wait, 1.), Visibility::Open);
    }
}

#[test]
fn invalid_recommendation_retains_the_request_and_notifies_the_asker() {
    let mut notes = Vec::new();
    let ask = "Ask: Ship it? | Why: The fix is ready. [1: Yes] [pick: 2]";
    let input = format!("## Waits on the user\n- {ask}\n- CI is green.");
    let visible = Source::inspect(&input, |text| notes.push(text.to_owned())).unwrap();
    assert_eq!(visible, [ask]);
    assert_eq!(notes, [ask, "CI is green."]);
}

#[test]
fn requests_inside_status_notes_stay_visible_with_a_correction() {
    for request in [
        "Please merge infra 890, CI is green.",
        "Status: I need your OK to deploy to production",
        "Merge yes given for 882, still need your yes for 890",
    ] {
        let input = format!("## Waits on the user\n- {request}");
        let mut notices = Vec::new();
        let rows = Source::inspect(&input, |s| notices.push(s.to_owned())).unwrap();
        assert_eq!(rows, [request]);
        assert_eq!(notices, [request]);
    }
}

#[test]
fn informal_bullets_get_corrections_and_keep_wrapped_text() {
    for prefix in ["", "1) ", "+ ", "  - "] {
        let input = format!("## Waits on the user\n{prefix}Please approve X\n  before release?");
        let mut notices = Vec::new();
        let rows = Source::inspect(&input, |s| notices.push(s.to_owned())).unwrap();
        assert_eq!(rows, ["Please approve X before release?"]);
        assert_eq!(notices, rows);
    }
}

#[test]
fn merge_choices_require_the_same_pull_number() {
    let text = "Merge: Merge combinaut/infra 890? | Why: Ready. [1: Yes] [2: Not now] [pick: 1] -> https://github.com/combinaut/infra/pull/890";
    assert!(crate::domain::todo::question::parse(text).is_some());
    let mismatch = text.replace("pull/890", "pull/891");
    assert!(crate::domain::todo::question::parse(&mismatch).is_none());
    assert_eq!(crate::domain::todo::choices(&mismatch), Vec::<&str>::new());
}
