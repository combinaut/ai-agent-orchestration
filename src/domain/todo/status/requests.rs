use super::*;

#[test]
fn negative_status_and_deferred_notes_are_quiet() {
    for note in ["No open questions.", "none right now, all merged"] {
        assert!(
            Source::waits(&format!("## Waits on the user\n- {note}"))
                .unwrap()
                .is_empty(),
            "{note}"
        );
    }
}

#[test]
fn nested_choices_stay_with_their_question() {
    let input = "## Waits on the user\n- Day?\n  - Today\n  - Tomorrow\n- Time?";
    assert_eq!(
        Source::waits(input).unwrap(),
        ["Day? Today Tomorrow", "Time?"]
    );
}

#[test]
fn merge_choices_require_the_named_repository() {
    for prefix in ["Merge: ", ""] {
        check_repository(prefix);
    }
}

fn check_repository(prefix: &str) {
    use crate::domain::todo::choices;
    let text = format!(
        "{prefix}Merge combinaut/infra 890? | Why: Ready. [1: Yes] [2: Not now] [pick: 1] -> https://github.com/combinaut/infra/pull/890"
    );
    assert_eq!(choices(&text), ["Yes", "Not now"]);
    for other in [
        "evil/infra/pull/890",
        "combinaut/shop/pull/890",
        "combinaut/infra/pull/891",
    ] {
        assert!(
            choices(&text.replace("combinaut/infra/pull/890", other)).is_empty(),
            "{prefix}{other}"
        );
    }
}

#[test]
fn short_merges_need_the_exact_open_pull_in_this_status() {
    let url = "https://github.com/combinaut/infra/pull/890";
    for title in [
        "Merge infra 890?",
        "Merge #890?",
        "Merge PR 890?",
        "Merge infra#890?",
    ] {
        check_open_pull("", title, url);
        check_open_pull("Merge: ", title, url);
    }
}

fn check_open_pull(prefix: &str, title: &str, url: &str) {
    use crate::domain::todo::choices;
    let text = format!("{prefix}{title} | Why: Ready. [1: Yes] [2: Not now] [pick: 1] -> {url}");
    assert_eq!(choices(&text), Vec::<&str>::new());
    let status = format!("## Waits on the user\n- {text}\n## Open PRs\n- {url}");
    let row = |s: &str| Source::waits(s).unwrap().remove(0);
    assert_eq!(choices(&row(&status)), ["Yes", "Not now"], "{title}");
    assert_eq!(
        choices(&row(&status.replacen("combinaut/", "evil/", 1))),
        Vec::<&str>::new()
    );
    assert_eq!(
        choices(&row(&status.replacen("pull/890", "pull/891", 1))),
        Vec::<&str>::new()
    );
    assert_eq!(
        choices(&row(&status.replace("## Open PRs", "## Closed PRs"))),
        Vec::<&str>::new()
    );
}

#[test]
fn deferred_note_with_can_stays_out() {
    let raw = "## Waits on the user\n- Ask later: the team can wait.";
    assert_eq!(Source::waits(raw).unwrap(), Vec::<String>::new());
}

#[test]
fn legacy_merge_checks_the_short_name_and_number() {
    let url = "https://github.com/org/infra/pull/12";
    for (title, allowed) in [
        ("Merge infra 12?", true),
        ("Merge shop 12?", false),
        ("Merge infra 13?", false),
    ] {
        let status = format!(
            "## Open PRs\n- {url}\n## Waits on the user\n- {title} [1: Yes] [2: No] -> {url}"
        );
        let rows = Source::waits(&status).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            crate::domain::todo::choices(&rows[0]).len(),
            if allowed { 2 } else { 0 }
        );
    }
}

#[test]
fn conversational_merges_require_the_same_pull() {
    let url = "https://github.com/combinaut/infra/pull/890";
    check_open_pull("", "Can I merge infra 890?", url);
    check_open_pull("Ask: ", "May we MERGE infra 890?", url);
    check_open_pull("", "Should we merge infra 890?", url);
    check_open_pull("", "Shall I merge infra 890?", url);
    check_repository("Can I ");
    let custom = format!("Can I merge combinaut/infra 891? [1: Merge it] [2: Wait] -> {url}");
    assert_eq!(crate::domain::todo::choices(&custom), Vec::<&str>::new());
    assert_eq!(
        crate::domain::todo::choices(&custom.replace("891", "890")),
        ["Merge it", "Wait"]
    );
}

#[test]
fn empty_status_phrases_do_not_hide_requests() {
    for note in [
        "No open questions right now.",
        "No open questions for you.",
        "Nothing waits on you.",
        "No decisions needed.",
        "Nothing to decide.",
    ] {
        let input = format!(
            "## Waits on the user\n- {note}\n- {note} Should I ship?\n- {note} Please confirm"
        );
        assert_eq!(
            Source::waits(&input).unwrap(),
            [
                format!("{note} Should I ship?"),
                format!("{note} Please confirm")
            ]
        );
    }
}

#[test]
fn separate_questions_under_a_heading_are_independent() {
    let input = "## Waits on the user\n- Prior?\n- Topic:\n  - Ship A?\n  - Ship B?\n    - Today\n    - Later";
    assert_eq!(
        Source::waits(input).unwrap(),
        ["Prior?", "Topic: Ship A?", "Topic: Ship B? Today Later"]
    );
}

#[test]
fn plain_details_under_a_heading_stay_with_the_request() {
    let input = "## Waits on the user\n- Topic:\n  - Ready today\n  - Ship A?\n  - Ship B?";
    assert_eq!(
        Source::waits(input).unwrap(),
        ["Topic: Ready today Ship A? Ship B?"]
    );
}

#[test]
fn mentions_of_merge_keep_the_askers_choices() {
    for (title, why, label) in [
        ("Which color?", "We merge after this.", "Red"),
        ("Which color?", "Ready.", "Merge it"),
        ("Which merge tool?", "Ready.", "Red"),
        ("Should we not merge infra 12?", "Ready.", "Red"),
    ] {
        let ask = format!("Ask: {title} | Why: {why} [1: {label}] [2: Blue] [pick: 1]");
        assert_eq!(crate::domain::todo::choices(&ask), [label, "Blue"]);
        assert!(!crate::domain::todo::question::malformed(&ask));
    }
}

#[test]
fn negated_merges_have_no_merge_buttons() {
    let url = "https://github.com/org/infra/pull/12";
    let input = format!(
        "## Open PRs\n- {url}\n## Waits on the user\n- Should we not merge infra 12? [1: Yes] [2: Not now] -> {url}"
    );
    let rows = Source::waits(&input).unwrap();
    assert_eq!(crate::domain::todo::choices(&rows[0]), Vec::<&str>::new());
}
